import { isMac } from './platform.ts';

/** Physical key codes keep saved shortcuts independent of the keyboard layout. */
export const SHORTCUT_ACTIONS = [
  'playPause', 'previous', 'next', 'seekBack', 'seekForward', 'openFiles',
  'addFolder', 'search', 'nowPlaying', 'toggleQueue', 'quit',
] as const;

export type ShortcutAction = typeof SHORTCUT_ACTIONS[number];
export type Shortcuts = Record<ShortcutAction, string>;

/** `Ctrl` stands for the main modifier: on a Mac that is Cmd, so saved and exported shortcuts look the same everywhere. */
const defaultShortcuts = (mac: boolean): Shortcuts => ({
  playPause: 'Space',
  previous: 'Ctrl+ArrowLeft',
  next: 'Ctrl+ArrowRight',
  seekBack: 'ArrowLeft',
  seekForward: 'ArrowRight',
  openFiles: 'Ctrl+KeyO',
  addFolder: 'Ctrl+Shift+KeyO',
  search: 'Ctrl+KeyF',
  nowPlaying: 'Ctrl+Shift+KeyP',
  // Cmd + Shift + Q logs the user out of a Mac.
  toggleQueue: mac ? 'Ctrl+Alt+KeyU' : 'Ctrl+Shift+KeyQ',
  quit: 'Ctrl+KeyQ',
});
export const DEFAULT_SHORTCUTS: Readonly<Shortcuts> = Object.freeze(defaultShortcuts(isMac));
/** On a Mac, Cmd + Alt + Space opens the search window of the Finder. */
export const defaultGlobalSearch = (mac = isMac): string => mac ? 'Ctrl+Shift+Space' : 'Ctrl+Alt+Space';

const KEY_CODE = /^(Key[A-Z]|Digit[0-9]|F(?:[1-9]|1[0-9]|2[0-4])|Arrow(?:Left|Right|Up|Down)|Space|Enter|Escape|Home|End|PageUp|PageDown|Insert|Delete|Backspace|Tab|Backquote|Minus|Equal|BracketLeft|BracketRight|Backslash|IntlBackslash|Semicolon|Quote|Comma|Period|Slash|Numpad(?:[0-9]|Add|Subtract|Multiply|Divide|Decimal|Enter|Equal))$/;
const MODIFIER_CODES = /^(Control|Alt|Shift|Meta)(Left|Right)$/;
const RESERVED = new Set(['Alt+F4', 'Alt+Tab', 'Alt+Escape', 'Alt+Space', 'Ctrl+Alt+Delete', 'Ctrl+Escape', 'Ctrl+Shift+Escape']);
/** Taken by macOS, or by the entries every Mac app has in the menu bar. */
const RESERVED_ON_MAC = new Set([
  'Ctrl+Space', 'Ctrl+Alt+Space', 'Ctrl+Tab', 'Ctrl+Shift+Tab', 'Ctrl+Alt+Escape', 'Ctrl+Shift+KeyQ', 'Ctrl+Alt+Shift+KeyQ',
  'Ctrl+Shift+Digit3', 'Ctrl+Shift+Digit4', 'Ctrl+Shift+Digit5', 'Ctrl+KeyH', 'Ctrl+Alt+KeyH', 'Ctrl+KeyM', 'Ctrl+KeyW', 'Ctrl+Comma',
  'Ctrl+KeyZ', 'Ctrl+Shift+KeyZ', 'Ctrl+KeyX', 'Ctrl+KeyC', 'Ctrl+KeyV', 'Ctrl+KeyA',
]);
const MODIFIERS = ['Ctrl', 'Alt', 'Shift', 'Meta'];

export interface ShortcutKeyEvent {
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
  isComposing?: boolean;
  getModifierState?: (key: string) => boolean;
}

export interface ShortcutError {
  code: 'invalid' | 'reserved' | 'conflict';
  action: ShortcutAction;
  otherAction?: ShortcutAction;
}

/** Missing keys use defaults, while an explicit empty value disables an action. */
export function resolveShortcuts(saved?: Record<string, string> | null, mac = isMac): Shortcuts {
  const defaults = defaultShortcuts(mac);
  return adaptShortcuts(Object.fromEntries(SHORTCUT_ACTIONS.map(action => [action, saved?.[action] ?? defaults[action]])) as Shortcuts, mac);
}

export function shortcutFromEvent(event: ShortcutKeyEvent, mac = isMac): string | null {
  if (!event.code || event.isComposing || MODIFIER_CODES.test(event.code) || event.getModifierState?.('AltGraph')) return null;
  // Ctrl on a Mac plays the part of the Windows key: the system uses it for itself.
  const [main, system] = mac ? [event.metaKey, event.ctrlKey] : [event.ctrlKey, event.metaKey];
  return [main && 'Ctrl', event.altKey && 'Alt', event.shiftKey && 'Shift', system && 'Meta', event.code].filter(Boolean).join('+');
}

export function validateShortcut(binding: string, mac = isMac): 'invalid' | 'reserved' | null {
  if (binding === '') return null;
  const parts = binding.split('+');
  const code = parts.pop() ?? '';
  if (parts.includes('Meta')) return 'reserved';
  if (!KEY_CODE.test(code) || parts.some(modifier => !MODIFIERS.includes(modifier))) return 'invalid';
  if ([...new Set(parts)].join('+') !== parts.join('+') || MODIFIERS.filter(modifier => parts.includes(modifier)).join('+') !== parts.join('+')) return 'invalid';
  if (RESERVED.has(binding) || (mac && RESERVED_ON_MAC.has(binding))) return 'reserved';
  return null;
}

/** A shortcut that works in every program must not take what they need themselves: on a German Mac, Alt + L types an @. */
export function validGlobalSearch(binding: string, mac = isMac): boolean {
  if (validateShortcut(binding, mac) || binding === 'Ctrl+KeyF') return false;
  return (mac ? /^(Ctrl\+|Alt\+(Shift\+)?(F\d|Arrow|Space|Enter|Home|End|Page))/ : /^(Ctrl|Alt)\+/).test(binding);
}

/** Settings from Windows or Linux may hold shortcuts that a Mac needs itself. They become the Mac's own, or none if that is in use. */
function adaptShortcuts(shortcuts: Shortcuts, mac: boolean): Shortcuts {
  const adapted = { ...shortcuts };
  for (const action of SHORTCUT_ACTIONS) {
    if (!mac || !RESERVED_ON_MAC.has(adapted[action])) continue;
    const own = defaultShortcuts(mac)[action];
    adapted[action] = Object.values(adapted).includes(own) ? '' : own;
  }
  return adapted;
}

export function validateShortcuts(shortcuts: Record<string, string>, mac = isMac): ShortcutError[] {
  const seen = new Map<string, ShortcutAction>();
  const errors: ShortcutError[] = [];
  for (const action of SHORTCUT_ACTIONS) {
    const binding = shortcuts[action];
    if (typeof binding !== 'string') { errors.push({ code: 'invalid', action }); continue; }
    const error = validateShortcut(binding, mac);
    if (error) { errors.push({ code: error, action }); continue; }
    if (!binding) continue;
    const otherAction = seen.get(binding);
    if (otherAction) errors.push({ code: 'conflict', action, otherAction });
    else seen.set(binding, action);
  }
  return errors;
}

/** Matches exact modifiers so Ctrl+Shift+O never also triggers Ctrl+O. */
export function findShortcutAction(event: ShortcutKeyEvent, saved?: Record<string, string> | null, mac = isMac): ShortcutAction | null {
  const binding = shortcutFromEvent(event, mac);
  if (!binding || validateShortcut(binding, mac)) return null;
  const shortcuts = resolveShortcuts(saved, mac);
  return SHORTCUT_ACTIONS.find(action => shortcuts[action] === binding) ?? null;
}

const KEY_LABELS: Record<string, string> = {
  ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓',
  Escape: 'Esc', Backspace: 'Backspace', PageUp: 'Page Up', PageDown: 'Page Down',
  Backquote: '`', Minus: '−', Equal: '=', BracketLeft: '[', BracketRight: ']',
  Backslash: '\\', IntlBackslash: '\\', Semicolon: ';', Quote: "'", Comma: ',', Period: '.', Slash: '/',
  NumpadAdd: 'Num +', NumpadSubtract: 'Num −', NumpadMultiply: 'Num ×', NumpadDivide: 'Num ÷',
  NumpadDecimal: 'Num .', NumpadEnter: 'Num Enter', NumpadEqual: 'Num =',
};

/** The letters on the keys of this keyboard, by the place of the key: on a German one, Y and Z have changed places. */
const letters: Record<string, string> = {};

/** Only the web view of Windows tells what is on the keys. Elsewhere the names of the American keyboard stay. */
export async function readKeyboard(keyboard = (globalThis.navigator as { keyboard?: { getLayoutMap?: () => Promise<Iterable<[string, string]>> } } | undefined)?.keyboard): Promise<void> {
  try {
    for (const [code, sign] of await keyboard?.getLayoutMap?.() ?? []) {
      if (/^Key[A-Z]$/.test(code) && /^\p{L}$/u.test(sign)) letters[code] = sign.toLocaleUpperCase();
    }
  } catch { /* The names of the American keyboard stay. */ }
}

/** The signs on a Mac's keys and in its menus, in the order Apple uses. */
const MAC_MODIFIERS: [string, string][] = [['Alt', '⌥'], ['Shift', '⇧'], ['Ctrl', '⌘']];

/** `space` is what the space bar is called in the language of the app. */
export function formatShortcut(binding: string, space: string, mac = isMac): string {
  const parts = binding.split('+');
  const label = (part: string) => part === 'Space' ? space : letters[part] ?? KEY_LABELS[part] ?? (/^Key[A-Z]$/.test(part) ? part.slice(3) : /^Digit[0-9]$/.test(part) ? part.slice(5) : /^Numpad[0-9]$/.test(part) ? `Num ${part.slice(6)}` : part);
  if (mac) return MAC_MODIFIERS.filter(([modifier]) => parts.includes(modifier)).map(([, sign]) => sign).join('') + label(parts[parts.length - 1]);
  return parts.map(label).join(' + ');
}

/** The form the menu bar of a Mac wants. It takes a key before a text field in a file dialog gets it, so keys without Cmd stay out. So do keys whose sign depends on the keyboard. */
export function menuAccelerator(binding = ''): string | undefined {
  return /^(?:Ctrl\+(?:Alt\+)?(?:Shift\+)?(?:Key[A-X]|Digit\d|Arrow\w+|Comma)|(?:Ctrl\+)?(?:Alt\+)?(?:Shift\+)?F\d+)$/.test(binding) ? binding.replace('Ctrl', 'CmdOrCtrl') : undefined;
}
