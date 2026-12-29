import assert from 'node:assert/strict';
import { test } from 'node:test';
import { DEFAULT_SHORTCUTS, SHORTCUT_ACTIONS, defaultGlobalSearch, findShortcutAction, formatShortcut, menuAccelerator, readKeyboard, resolveShortcuts, shortcutFromEvent, validateShortcut, validateShortcuts, validGlobalSearch } from './shortcuts.ts';

const key = (code, modifiers = {}) => ({ code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...modifiers });

test('all defaults are complete, unique and valid', () => {
  assert.deepEqual(Object.keys(DEFAULT_SHORTCUTS), SHORTCUT_ACTIONS);
  assert.deepEqual(validateShortcuts(DEFAULT_SHORTCUTS), []);
  assert.equal(findShortcutAction(key('KeyP', { ctrlKey: true, shiftKey: true })), 'nowPlaying');
});

test('saved preferences preserve disabled bindings and migrate newly introduced actions', () => {
  const saved = { openFiles: '', playPause: 'Ctrl+Space', oldAction: 'KeyX' };
  const resolved = resolveShortcuts(saved);
  assert.equal(resolved.openFiles, '');
  assert.equal(resolved.playPause, 'Ctrl+Space');
  assert.equal(resolved.nowPlaying, DEFAULT_SHORTCUTS.nowPlaying);
  assert.equal('oldAction' in resolved, false);
  assert.equal(findShortcutAction(key('KeyO', { ctrlKey: true }), saved), null);
  assert.equal(saved.oldAction, 'KeyX');
});

test('matching uses physical codes and exact modifier combinations', () => {
  assert.equal(findShortcutAction({ ...key('KeyO', { ctrlKey: true }), key: 'ö' }), 'openFiles');
  assert.equal(findShortcutAction(key('KeyO', { ctrlKey: true, shiftKey: true })), 'addFolder');
  assert.equal(findShortcutAction(key('KeyO', { ctrlKey: true, altKey: true })), null);
  assert.equal(findShortcutAction(key('ArrowLeft')), 'seekBack');
  assert.equal(findShortcutAction(key('ArrowLeft', { ctrlKey: true })), 'previous');
});

test('composition, AltGraph and standalone modifiers never become shortcuts', () => {
  assert.equal(shortcutFromEvent(key('ControlLeft', { ctrlKey: true })), null);
  assert.equal(shortcutFromEvent(key('KeyQ', { ctrlKey: true, altKey: true, getModifierState: state => state === 'AltGraph' })), null);
  assert.equal(shortcutFromEvent(key('KeyA', { isComposing: true })), null);
  assert.equal(findShortcutAction(key('Space', { isComposing: true })), null);
});

test('canonical validation rejects malformed, duplicate and out-of-order modifiers', () => {
  for (const binding of ['Shift+Ctrl+KeyA', 'Ctrl+Ctrl+KeyA', 'Control+KeyA', 'Ctrl+', 'Keya', 'F25', 'ShiftLeft', 'Ctrl+KeyA+KeyB']) {
    assert.equal(validateShortcut(binding), 'invalid', binding);
  }
  for (const binding of ['', 'Ctrl+Alt+Shift+KeyA', 'F24', 'NumpadEqual', 'Ctrl+IntlBackslash']) {
    assert.equal(validateShortcut(binding), null, binding);
  }
});

test('operating-system reserved shortcuts are rejected', () => {
  for (const binding of ['Alt+F4', 'Alt+Tab', 'Alt+Escape', 'Alt+Space', 'Ctrl+Alt+Delete', 'Ctrl+Escape', 'Ctrl+Shift+Escape', 'Meta+KeyL', 'Ctrl+Meta+KeyA']) {
    assert.equal(validateShortcut(binding), 'reserved', binding);
  }
  assert.equal(findShortcutAction(key('KeyQ', { metaKey: true })), null);
});

test('conflicts identify the action to resolve, while several disabled actions are valid', () => {
  const conflicted = { ...DEFAULT_SHORTCUTS, next: 'Space' };
  assert.deepEqual(validateShortcuts(conflicted), [{ code: 'conflict', action: 'next', otherAction: 'playPause' }]);
  assert.deepEqual(validateShortcuts({ ...DEFAULT_SHORTCUTS, next: '', previous: '' }), []);
  assert.equal(validateShortcuts({ ...DEFAULT_SHORTCUTS, playPause: 'Alt+F4' })[0].code, 'reserved');
});

test('display labels remove DOM prefixes and distinguish numpad codes', () => {
  assert.equal(formatShortcut('Ctrl+Shift+KeyP', 'Space'), 'Ctrl + Shift + P');
  assert.equal(formatShortcut('Ctrl+ArrowLeft', 'Space'), 'Ctrl + ←');
  assert.equal(formatShortcut('Alt+Digit1', 'Space'), 'Alt + 1');
  assert.equal(formatShortcut('Numpad1', 'Space'), 'Num 1');
  assert.equal(formatShortcut('', 'Space'), '');
});

test('on a Mac, Cmd takes the place of Ctrl', () => {
  assert.equal(shortcutFromEvent(key('KeyO', { metaKey: true, shiftKey: true }), true), 'Ctrl+Shift+KeyO');
  assert.equal(findShortcutAction(key('KeyO', { metaKey: true }), null, true), 'openFiles');
  assert.equal(findShortcutAction(key('KeyO', { ctrlKey: true }), null, true), null);
  assert.equal(findShortcutAction(key('Space'), null, true), 'playPause');
  assert.equal(findShortcutAction(key('KeyU', { metaKey: true, altKey: true }), null, true), 'toggleQueue');
  assert.equal(validateShortcut(shortcutFromEvent(key('KeyK', { ctrlKey: true }), true), true), 'reserved');
});

test('on a Mac, shortcuts are shown with the signs of its menus', () => {
  assert.equal(formatShortcut('Ctrl+Shift+KeyO', 'Space', true), '⇧⌘O');
  assert.equal(formatShortcut('Ctrl+Alt+KeyU', 'Space', true), '⌥⌘U');
  assert.equal(formatShortcut('Ctrl+ArrowLeft', 'Space', true), '⌘←');
  assert.equal(formatShortcut('Ctrl+Space', 'Leertaste', true), '⌘Leertaste');
  assert.equal(formatShortcut('', 'Space', true), '');
});

test('on a Mac, what the system and its menus use cannot be assigned', () => {
  assert.deepEqual(validateShortcuts(resolveShortcuts(null, true), true), []);
  assert.equal(validateShortcut(defaultGlobalSearch(true), true), null);
  for (const binding of ['Ctrl+Shift+KeyQ', 'Ctrl+Space', 'Ctrl+Alt+Space', 'Ctrl+KeyC', 'Ctrl+KeyW', 'Ctrl+Comma', 'Alt+F4']) {
    assert.equal(validateShortcut(binding, true), 'reserved', binding);
  }
  assert.equal(validateShortcut('Ctrl+Shift+KeyQ'), null);
});

test('shortcuts from Windows become usable on a Mac and stay as they are elsewhere', () => {
  const windows = { ...DEFAULT_SHORTCUTS, playPause: 'Ctrl+KeyM', next: 'Ctrl+KeyE' };
  const mac = resolveShortcuts(windows, true);
  assert.equal(mac.toggleQueue, 'Ctrl+Alt+KeyU');
  assert.equal(mac.playPause, 'Space');
  assert.equal(mac.next, 'Ctrl+KeyE');
  assert.deepEqual(validateShortcuts(mac, true), []);
  assert.equal(resolveShortcuts({ ...windows, next: 'Ctrl+Alt+KeyU' }, true).toggleQueue, '');
  assert.deepEqual(resolveShortcuts(windows), windows);
});

test('the menu bar of a Mac gets only keys that no text field needs', () => {
  assert.equal(menuAccelerator('Ctrl+Shift+KeyO'), 'CmdOrCtrl+Shift+KeyO');
  assert.equal(menuAccelerator('Ctrl+ArrowLeft'), 'CmdOrCtrl+ArrowLeft');
  assert.equal(menuAccelerator('F5'), 'F5');
  for (const binding of ['', 'Space', 'ArrowLeft', 'KeyP', 'Shift+KeyP', 'Alt+KeyP', 'Ctrl+KeyZ', 'Ctrl+Minus', 'Ctrl+IntlBackslash']) assert.equal(menuAccelerator(binding), undefined, binding);
});

test('a shortcut for every program leaves the others their keys', () => {
  for (const mac of [true, false]) {
    assert.equal(validGlobalSearch(defaultGlobalSearch(mac), mac), true);
    for (const binding of ['', 'Space', 'Shift+F5', 'Ctrl+KeyF', 'Meta+Space', 'Alt+F4']) assert.equal(validGlobalSearch(binding, mac), false, binding);
    for (const binding of ['Ctrl+Alt+KeyL', 'Alt+F5', 'Alt+Shift+ArrowUp']) assert.equal(validGlobalSearch(binding, mac), true, binding);
    // With Alt a Mac types signs such as @, [ and |.
    for (const binding of ['Alt+KeyL', 'Alt+Shift+KeyL', 'Alt+Digit5', 'Alt+Comma']) assert.equal(validGlobalSearch(binding, mac), !mac, binding);
  }
});

test('the space bar has the name it has in the language of the app', () => {
  assert.equal(formatShortcut('Ctrl+Alt+Space', 'Leertaste'), 'Ctrl + Alt + Leertaste');
  assert.equal(formatShortcut('Space', 'Leertaste'), 'Leertaste');
});

test('shortcuts show what is on the keys of this keyboard', async () => {
  const layout = signs => ({ getLayoutMap: async () => new Map(Object.entries(signs)) });
  await readKeyboard(undefined);
  await readKeyboard({ getLayoutMap: () => Promise.reject(new Error('not allowed')) });
  assert.equal(formatShortcut('Ctrl+Alt+KeyY', 'Space'), 'Ctrl + Alt + Y');
  await readKeyboard(layout({ KeyY: 'z', KeyZ: 'y', KeyM: ',', BracketLeft: 'ü', KeyA: 'a' }));
  assert.equal(formatShortcut('Ctrl+Alt+KeyY', 'Space'), 'Ctrl + Alt + Z');
  assert.equal(formatShortcut('Ctrl+Alt+KeyZ', 'Space'), 'Ctrl + Alt + Y');
  assert.equal(formatShortcut('Ctrl+KeyM', 'Space'), 'Ctrl + M');
  await readKeyboard(layout({ KeyY: 'y', KeyZ: 'z' }));
});
