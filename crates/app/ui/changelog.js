// The changelog (Updates menu → Changelog, ☰ → Changelog, or the command
// palette): every change to the app, newest first, one entry per merged
// pull request. The text is CHANGELOG.md at the top of the repository,
// built into the exe (CI brings it up to date before each build with
// tools/changelog.py), so it works offline and lists exactly what this
// build holds. Builds on GitHub that aren't installed yet come from the
// Updates menu's last check. Entries newer than the last time the
// changelog was opened are marked New; that point is kept in updates.json.
(function () {
  'use strict';

  var box = document.getElementById('changelog');
  if (!box) return;
  var list = box.querySelector('.cl-list');
  var search = box.querySelector('.cl-search');
  var MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July',
    'August', 'September', 'October', 'November', 'December'];

  function send(message) {
    if (window.ipc && window.ipc.postMessage) window.ipc.postMessage(JSON.stringify(message));
  }

  function esc(s) {
    return String(s == null ? '' : s).replace(/[&<>"]/g, function (c) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c];
    });
  }

  // The markdown the entries use: `code`, **bold** and *italic*.
  function inline(text) {
    var parts = String(text).split('`');
    return parts.map(function (p, i) {
      if (i % 2) return '<code>' + esc(p) + '</code>';
      return esc(p)
        .replace(/\*\*([^*]+)\*\*/g, '<b>$1</b>')
        .replace(/(^|[\s(])\*([^*\s][^*]*)\*/g, '$1<i>$2</i>')
        .replace(/(^|[\s(])_([^_\s][^_]*)_(?=[\s).,;:]|$)/g, '$1<i>$2</i>');
    }).join('');
  }

  // "## #110 · 2026-12-26 · Title" followed by "- bullet" lines.
  function parse(text) {
    var out = [];
    var cur = null;
    String(text || '').split(/\r?\n/).forEach(function (line) {
      var m = /^## #(\d+) · (\d{4}-\d{2}-\d{2}) · (.*)$/.exec(line);
      if (m) {
        var title = m[3].trim();
        var open = / \(not merged yet\)$/.test(title);
        cur = {
          pr: Number(m[1]),
          date: m[2],
          title: title.replace(/ \(not merged yet\)$/, ''),
          open: open,
          items: []
        };
        out.push(cur);
      } else if (cur && /^[-*] /.test(line)) {
        cur.items.push(line.slice(2).trim());
      } else if (cur && /^\s+\S/.test(line) && cur.items.length) {
        cur.items[cur.items.length - 1] += ' ' + line.trim();
      }
    });
    return out;
  }

  var entries = parse(window.CHANGELOG_MD);
  var newest = entries.reduce(function (n, e) { return e.open ? n : Math.max(n, e.pr); }, 0);

  // The newest entry seen when the changelog was last opened. Until the
  // app has said, nothing counts as new.
  var seen = null;

  function seenPoint() {
    var st = window.updater && window.updater.state && window.updater.state();
    var s = st && st.status && st.status.settings;
    if (s && typeof s.changelogSeen === 'number') return s.changelogSeen;
    return seen;
  }

  function isNew(e) {
    var s = seenPoint();
    return s != null && !e.open && e.pr > s;
  }

  function newCount() {
    var s = seenPoint();
    if (s == null) return 0;
    return entries.filter(isNew).length;
  }

  function dateText(d) {
    var p = d.split('-');
    return Number(p[2]) + ' ' + MONTHS[Number(p[1]) - 1].slice(0, 3) + ' ' + p[0];
  }

  function monthText(d) {
    var p = d.split('-');
    return MONTHS[Number(p[1]) - 1] + ' ' + p[0];
  }

  function matches(e, words) {
    if (!words.length) return true;
    var hay = (e.title + ' ' + e.items.join(' ') + ' #' + e.pr).toLowerCase();
    return words.every(function (w) { return hay.indexOf(w) >= 0; });
  }

  function entryHtml(e, fresh) {
    return '<div class="cl-entry' + (fresh ? ' fresh' : '') + (e.open ? ' unmerged' : '') + '">' +
      '<div class="cl-title">' + inline(e.title) +
      (fresh ? ' <span class="cl-new">New</span>' : '') +
      (e.open ? ' <span class="cl-pr-build">This pull request</span>' : '') + '</div>' +
      '<div class="cl-meta">' + (e.open ? 'Not merged yet' : dateText(e.date)) + ' · PR #' + e.pr + '</div>' +
      (e.items.length ? '<ul>' + e.items.map(function (i) { return '<li>' + inline(i) + '</li>'; }).join('') + '</ul>' : '') +
      '</div>';
  }

  // Newer builds on GitHub, from the Updates menu's last check.
  function pendingHtml() {
    var st = window.updater && window.updater.state && window.updater.state();
    var found = st && st.found;
    if (!found || !found.update) return '';
    var changes = found.changes || [];
    return '<div class="cl-pending">' +
      '<div class="cl-title">' + esc(found.update.label) + ' is available <button class="cl-update">Update…</button></div>' +
      '<div class="cl-meta">Not installed yet. What it adds:</div>' +
      (changes.length ? '<ul>' + changes.map(function (c) { return '<li>' + inline(c) + '</li>'; }).join('') + '</ul>' : '') +
      '</div>';
  }

  function draw() {
    var words = search.value.toLowerCase().split(/\s+/).filter(Boolean);
    var html = words.length ? '' : pendingHtml();
    var month = '';
    var shown = 0;
    entries.forEach(function (e) {
      if (!matches(e, words)) return;
      var m = e.open ? 'In this build' : monthText(e.date);
      if (m !== month) {
        month = m;
        html += '<h3 class="cl-month">' + esc(m) + '</h3>';
      }
      html += entryHtml(e, isNew(e));
      shown++;
    });
    if (!shown) html += '<p class="cl-empty">' + (entries.length ? 'Nothing matches.' : 'This build has no changelog.') + '</p>';
    list.innerHTML = html;
    var st = window.updater && window.updater.state && window.updater.state();
    box.querySelector('.cl-this').textContent = (st && st.status && st.status.label) || '';
    var n = newCount();
    box.querySelector('.cl-count').textContent = entries.length +
      (entries.length === 1 ? ' change' : ' changes') + (n ? ', ' + n + ' new since you last looked' : '');
  }

  function open() {
    search.value = '';
    draw();
    box.classList.add('open');
    list.scrollTop = 0;
    setTimeout(function () { search.focus(); }, 0);
    // Everything in this build has now been seen.
    if (newest && seenPoint() !== newest) {
      seen = newest;
      send({ type: 'updateSettings', changelogSeen: newest });
    }
  }

  function close() { box.classList.remove('open'); }

  search.addEventListener('input', draw);
  box.querySelector('.cl-close').addEventListener('click', close);
  box.addEventListener('mousedown', function (e) { if (e.target === box) close(); });
  box.addEventListener('click', function (e) {
    if (e.target.closest('.cl-update') && window.updater && window.updater.offerUpdate) {
      close();
      window.updater.offerUpdate();
    }
  });
  document.addEventListener('keydown', function (e) {
    if (e.key === 'Escape' && box.classList.contains('open')) {
      e.preventDefault();
      e.stopPropagation();
      close();
    }
  }, true);

  window.changelog = {
    open: open,
    close: close,
    newCount: newCount,
    entries: function () { return entries; },
    // The first time the app runs with a changelog it starts from here,
    // so the whole history doesn't show as new.
    settle: function (settings) {
      if (settings && settings.changelogSeen == null && newest) {
        seen = newest;
        send({ type: 'updateSettings', changelogSeen: newest });
      }
    }
  };

  if (window.palette && window.palette.register) {
    window.palette.register({ id: 'changelog.open', title: 'Changelog: what changed in each build', keywords: 'changelog changes whats new what\'s new release notes history version updates', view: 'any', run: open });
  }
})();
