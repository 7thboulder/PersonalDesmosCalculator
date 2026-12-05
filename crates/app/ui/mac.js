// Only in the Mac build, before every other script. Desmos on a Mac uses
// Cmd where Windows uses Ctrl; the panel's shortcuts already take Cmd
// (they check metaKey as well as ctrlKey), so this only does two things:
//
// * Option changes the letter a key types (Option+K is "˚"), so with Cmd or
//   Ctrl held, a shortcut's key is read from the physical key instead, and
//   Cmd+Option+K opens the keypad as Ctrl+Alt+K does on Windows.
// * Shortcut labels (button tooltips, the help boxes, the menus and the
//   reference panel) say ⌘, ⌥ and ⇧ instead of Ctrl, Alt and Shift. What
//   a person types in rows, notes and documents is never touched.
(function () {
  window.GRAPHCALC_MAC = true;
  document.documentElement.classList.add('mac');

  window.addEventListener('keydown', function (e) {
    if (!e.altKey || !(e.metaKey || e.ctrlKey)) return;
    var m = /^(?:Key([A-Z])|Digit([0-9]))$/.exec(e.code || '');
    var k = m ? (m[1] ? (e.shiftKey ? m[1] : m[1].toLowerCase()) : m[2])
      : e.code === 'Slash' ? '/' : null;
    if (k && e.key !== k) {
      try { Object.defineProperty(e, 'key', { value: k }); } catch (err) { /* keep it */ }
    }
  }, true);

  function mac(text) {
    return text
      .replace(/\bCtrl\+Alt\+Shift\+/g, '⌘⌥⇧')
      .replace(/\bCtrl\+Shift\+/g, '⌘⇧')
      .replace(/\bCtrl\+Alt\+/g, '⌘⌥')
      .replace(/\bCtrl\+/g, '⌘');
  }

  // Places whose text is the app's own: menus, help boxes, the reference.
  var LABELS = '.overlay, #file-menu, #reference, .key';

  function relabelTitles(root) {
    if (root.nodeType !== 1) return;
    if (root.title && root.title.indexOf('Ctrl+') >= 0) root.title = mac(root.title);
    var all = root.querySelectorAll('[title*="Ctrl+"]');
    for (var i = 0; i < all.length; i++) all[i].title = mac(all[i].title);
  }

  function relabelText(root) {
    var el = root.nodeType === 1 ? root : root.parentElement;
    if (!el || !el.closest || !el.closest(LABELS)) {
      // Not inside a label area itself; it may still hold one.
      if (root.nodeType === 1) {
        var inner = root.querySelectorAll(LABELS);
        for (var j = 0; j < inner.length; j++) relabelText(inner[j]);
      }
      return;
    }
    if (el.closest('.mq-editable-field, [contenteditable="true"], textarea, input')) return;
    if (root.nodeType === 3) {
      if (root.nodeValue.indexOf('Ctrl+') >= 0) root.nodeValue = mac(root.nodeValue);
      return;
    }
    var walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, null);
    var node;
    while ((node = walker.nextNode())) {
      if (node.nodeValue.indexOf('Ctrl+') >= 0 &&
          !(node.parentElement && node.parentElement.closest('.mq-editable-field, [contenteditable="true"]'))) {
        node.nodeValue = mac(node.nodeValue);
      }
    }
  }

  function start() {
    relabelTitles(document.body);
    relabelText(document.body);
    new MutationObserver(function (changes) {
      for (var i = 0; i < changes.length; i++) {
        var c = changes[i];
        if (c.type === 'attributes') {
          if (c.target.title && c.target.title.indexOf('Ctrl+') >= 0) c.target.title = mac(c.target.title);
        } else if (c.type === 'characterData') {
          if (c.target.nodeValue.indexOf('Ctrl+') >= 0) relabelText(c.target);
        } else {
          for (var j = 0; j < c.addedNodes.length; j++) {
            var n = c.addedNodes[j];
            if (n.nodeType === 1) relabelTitles(n);
            if ((n.textContent || '').indexOf('Ctrl+') >= 0) relabelText(n);
          }
        }
      }
    }).observe(document.body, {
      subtree: true, childList: true, characterData: true,
      attributes: true, attributeFilter: ['title'],
    });
  }

  if (document.body) start();
  else document.addEventListener('DOMContentLoaded', start);
})();
