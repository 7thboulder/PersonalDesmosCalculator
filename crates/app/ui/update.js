// The Updates menu (the circular arrow beside the reference and help
// buttons): this exe's build number, checking GitHub for new builds on a
// timer, installing them (main builds, or any open pull request's build)
// and going back to the previous version. The app does the downloading
// and swapping; see src/update.rs.
(function () {
  'use strict';

  var menu = document.getElementById('update-menu');
  var box = document.getElementById('update-box');
  var toggles = document.querySelectorAll('.update-toggle');
  var INTERVAL_NAMES = { 15: '15 minutes', 30: '30 minutes', 60: 'hour', 180: '3 hours', 360: '6 hours', 720: '12 hours', 1440: 'day' };
  // How long after the app opens the first check waits.
  var FIRST_CHECK_MS = 20000;

  var status = null;     // what the app says about this exe and the settings
  var found = null;      // the last check's result
  var checking = false;
  var installing = null; // the label being installed
  var lastChecked = null;
  var timer = null;
  var error = '';

  function send(message) {
    if (window.ipc && window.ipc.postMessage) window.ipc.postMessage(JSON.stringify(message));
  }

  function esc(s) {
    return String(s == null ? '' : s).replace(/[&<>"]/g, function (c) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c];
    });
  }

  function time(d) {
    return d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
  }

  function intervalText(m) {
    return INTERVAL_NAMES[m] || m + ' minutes';
  }

  // ---- The menu ---------------------------------------------------------------

  function render() {
    if (!status) return;
    var s = status.settings;
    menu.querySelector('.up-label').textContent = status.label;
    menu.querySelector('[data-up-set="autoCheck"]').checked = !!s.autoCheck;
    menu.querySelector('[data-up-set="autoInstall"]').checked = !!s.autoInstall;
    var select = menu.querySelector('[data-up-set="intervalMinutes"]');
    if (!select.options.length) {
      status.intervals.forEach(function (m) {
        var o = document.createElement('option');
        o.value = m;
        o.textContent = intervalText(m);
        select.appendChild(o);
      });
    }
    select.value = String(s.intervalMinutes);
    select.disabled = !s.autoCheck;
    menu.querySelector('.up-interval').classList.toggle('off', !s.autoCheck);

    var state = menu.querySelector('.up-state');
    var main = menu.querySelector('.up-main');
    var text = '', cls = '';
    main.disabled = false;
    if (installing) {
      text = 'Downloading ' + installing + '…';
      main.textContent = 'Downloading…';
      main.disabled = true;
      main.dataset.up = 'none';
    } else if (status.pending) {
      text = (s.installed || 'A new build') + ' is installed. Restart to start using it.';
      cls = 'ready';
      main.textContent = 'Restart now';
      main.dataset.up = 'restart';
    } else if (found && found.update) {
      text = found.update.label + ' is available.';
      cls = 'ready';
      main.textContent = "See what's new and update";
      main.dataset.up = 'update';
    } else {
      if (checking) text = 'Checking…';
      else if (error) { text = error; cls = 'error'; }
      else if (found && status.build == null) text = 'Local build, so it is never told it is behind. Newest is ' + (found.latest ? found.latest.label : 'not published yet') + '.';
      else if (found) text = 'Up to date' + (lastChecked ? ' (checked ' + time(lastChecked) + ')' : '') + '.';
      main.textContent = checking ? 'Checking…' : 'Check now';
      main.disabled = checking;
      main.dataset.up = 'check';
    }
    state.textContent = text;
    state.className = 'up-state' + (cls ? ' ' + cls : '');

    var prs = (found && found.prs) || [];
    var pr = menu.querySelector('[data-up="pr"]');
    pr.disabled = !prs.length || !!installing;
    menu.querySelector('.up-pr-name').textContent = prs.length
      ? prs[0].title + ' (' + prs[0].label + ')'
      : found ? 'No open pull request has a build' : 'Check first to see pull request builds';
    menu.querySelector('[data-up="prs"]').style.display = prs.length > 1 ? '' : 'none';
    var back = menu.querySelector('[data-up="back"]');
    back.disabled = !status.canGoBack || !!installing;
    menu.querySelector('.up-back-name').textContent = status.canGoBack
      ? (s.previous || 'The build before this one')
      : 'No previous version is kept yet';

    var fresh = window.changelog ? window.changelog.newCount() : 0;
    menu.querySelector('.up-cl-name').textContent = fresh
      ? fresh + (fresh === 1 ? ' new change' : ' new changes') + ' since you last looked'
      : 'What changed in each build';

    var dot = !!(found && found.update) || status.pending;
    toggles.forEach(function (t) { t.classList.toggle('has-update', dot); });
  }

  function openMenu(button) {
    var r = button.getBoundingClientRect();
    menu.style.top = (r.bottom + 6) + 'px';
    menu.style.left = Math.max(6, Math.min(window.innerWidth - 282, r.right - 270)) + 'px';
    menu.classList.add('open');
    toggles.forEach(function (t) { t.classList.toggle('on', t === button); });
    render();
  }

  function closeMenu() {
    menu.classList.remove('open');
    toggles.forEach(function (t) { t.classList.remove('on'); });
  }

  toggles.forEach(function (t) {
    t.addEventListener('mousedown', function (e) {
      e.stopPropagation();
      e.preventDefault();
      if (menu.classList.contains('open')) closeMenu();
      else openMenu(t);
    });
  });
  menu.addEventListener('mousedown', function (e) { e.stopPropagation(); });
  document.addEventListener('mousedown', closeMenu);

  menu.addEventListener('change', function (e) {
    var key = e.target.dataset && e.target.dataset.upSet;
    if (!key) return;
    var change = { type: 'updateSettings' };
    change[key] = key === 'intervalMinutes' ? Number(e.target.value) : e.target.checked;
    send(change);
  });

  menu.addEventListener('click', function (e) {
    var b = e.target.closest('button');
    if (!b || b.disabled) return;
    var what = b.dataset.up;
    if (what === 'check') check(false);
    else if (what === 'update' && found && found.update) { closeMenu(); offer(found.update, found.changes); }
    else if (what === 'restart') restart();
    else if (what === 'pr' && found && found.prs.length) { closeMenu(); offer(found.prs[0], found.prs[0].changes); }
    else if (what === 'prs') { closeMenu(); pickPr(); }
    else if (what === 'back') { closeMenu(); confirmBack(); }
    else if (what === 'changelog') { closeMenu(); if (window.changelog) window.changelog.open(); }
  });

  // ---- Checking ---------------------------------------------------------------

  function check(quiet) {
    if (checking) return;
    checking = true;
    error = '';
    render();
    send({ type: 'updateCheck', quiet: quiet });
  }

  function schedule(first) {
    clearTimeout(timer);
    timer = null;
    if (!status || !status.settings.autoCheck) return;
    var wait = first ? FIRST_CHECK_MS : status.settings.intervalMinutes * 60000;
    timer = setTimeout(function () {
      check(true);
      schedule(false);
    }, wait);
  }

  // ---- The dialog ---------------------------------------------------------------

  function dialog(title, intro, changes, buttons, listHtml) {
    box.querySelector('.up-title').textContent = title;
    box.querySelector('.up-intro').textContent = intro || '';
    box.querySelector('.up-changes').innerHTML = (changes || []).map(function (c) {
      return '<li>' + esc(c) + '</li>';
    }).join('');
    box.querySelector('.up-list').innerHTML = listHtml || '';
    box.querySelector('.up-error').textContent = '';
    var row = box.querySelector('.up-buttons');
    row.innerHTML = '';
    buttons.forEach(function (b) {
      var el = document.createElement('button');
      el.textContent = b.text;
      if (b.primary) el.className = 'primary';
      el.addEventListener('click', b.run);
      row.appendChild(el);
    });
    box.classList.add('open');
  }

  function closeDialog() { box.classList.remove('open'); }
  box.addEventListener('mousedown', function (e) { if (e.target === box) closeDialog(); });
  document.addEventListener('keydown', function (e) {
    if (e.key === 'Escape' && box.classList.contains('open')) closeDialog();
  });

  // What a build changes, then install it now or for the next start.
  function offer(release, changes) {
    var intro = release.pr
      ? 'This build is from pull request #' + release.pr + ', which isn’t merged yet: “' + release.title + '”.'
      : 'Changes since ' + status.label + ':';
    dialog(release.label, intro, changes && changes.length ? changes : ['(No notes for this build)'], [
      { text: 'Cancel', run: closeDialog },
      { text: 'Update, restart later', run: function () { install(release, 'later'); } },
      { text: 'Update and restart', primary: true, run: function () { install(release, 'restart'); } }
    ]);
  }

  function pickPr() {
    var prs = (found && found.prs) || [];
    var html = prs.map(function (p, i) {
      return '<div class="pr"><span>' + esc(p.title) + '<small>' + esc(p.label) +
        (p.published ? ' · ' + esc(new Date(p.published).toLocaleString()) : '') +
        '</small></span><button data-pr="' + i + '">Install…</button></div>';
    }).join('');
    dialog('Pull request builds', 'Builds of pull requests that aren’t merged yet, newest first.', [], [
      { text: 'Close', run: closeDialog }
    ], html);
    box.querySelectorAll('[data-pr]').forEach(function (b) {
      b.addEventListener('click', function () {
        var p = prs[Number(b.dataset.pr)];
        offer(p, p.changes);
      });
    });
  }

  function confirmBack() {
    var to = status.settings.previous || 'the build before this one';
    dialog('Go back to ' + to + '?', 'The app swaps back to the version it kept before the last update. Doing this again returns to this one.', [], [
      { text: 'Cancel', run: closeDialog },
      { text: 'Go back and restart', primary: true, run: function () { send({ type: 'updateGoBack' }); } }
    ]);
  }

  function install(release, then) {
    installing = release.label;
    closeDialog();
    render();
    send({ type: 'updateInstall', exe: release.exe, label: release.label, then: then });
  }

  function askRestart(label, changes) {
    dialog(label + ' is installed', 'Restart now to start using it, or it starts the next time you open the app.', changes, [
      { text: 'Later', run: closeDialog },
      { text: 'Restart now', primary: true, run: restart }
    ]);
  }

  function restart() {
    // Unsaved typing in a document is saved first; the graph is autosaved.
    if (window.doc && window.doc.flush) window.doc.flush();
    send({ type: 'updateRestart' });
  }

  // ---- Replies from the app ---------------------------------------------------------

  window.updater = {
    init: function (s) {
      var first = !status;
      var before = status && JSON.stringify(status.settings);
      status = s;
      if (window.changelog) window.changelog.settle(s.settings);
      if (first || before !== JSON.stringify(s.settings)) schedule(first);
      render();
    },
    // For the changelog: this exe's details and the last check's result.
    state: function () { return { status: status, found: found }; },
    offerUpdate: function () {
      if (found && found.update) offer(found.update, found.changes);
    },
    checked: function (result) {
      checking = false;
      lastChecked = new Date();
      if (!result.ok) {
        error = result.error || 'The check failed.';
        render();
        return;
      }
      error = '';
      found = result;
      render();
      var u = result.update;
      if (!result.quiet || !u || installing) return;
      // Already installed and waiting for a restart.
      if (status.pending && status.settings.installed === u.label) return;
      if (status.settings.autoInstall) {
        installing = u.label;
        render();
        send({ type: 'updateInstall', exe: u.exe, label: u.label, then: 'ask' });
      }
    },
    installed: function (result) {
      installing = null;
      if (result.status) status = result.status;
      render();
      if (!result.ok) {
        dialog('The update didn’t install', '', [], [{ text: 'Close', run: closeDialog }]);
        box.querySelector('.up-error').textContent = result.error;
        return;
      }
      if (result.then === 'restart') restart();
      else if (result.then === 'ask') {
        var changes = found && found.update && found.update.label === result.label ? found.changes : [];
        askRestart(result.label, changes);
      }
    },
    wentBack: function (result) {
      if (result.status) status = result.status;
      render();
      if (!result.ok) {
        dialog('Couldn’t go back', '', [], [{ text: 'Close', run: closeDialog }]);
        box.querySelector('.up-error').textContent = result.error;
        return;
      }
      restart();
    }
  };

  send({ type: 'updateInit' });
})();
