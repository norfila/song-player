import { useEffect, useState } from 'react';
import type { TFunction } from 'i18next';
import type { CheckMenuItem, MenuItem, PredefinedMenuItem, PredefinedMenuItemOptions, Submenu } from '@tauri-apps/api/menu';
import { api, isDesktop } from '../lib/backend';
import { isMac } from '../lib/platform';
import { menuAccelerator } from '../lib/shortcuts';

export interface MenuEntry {
  id: string;
  label: string;
  action?: () => void;
  binding?: string;
  checked?: boolean;
  disabled?: boolean;
  separator?: boolean;
}
/** An entry macOS carries out itself. */
interface SystemEntry { id: string; label: string; system: PredefinedMenuItemOptions['item']; separator?: boolean }
interface BarMenu { id: string; label: string; entries: (MenuEntry | SystemEntry)[] }

/** A Mac shows the menus at the top of the screen. The ones in the window would close there before a click arrives. */
export const inMenuBar = isMac && isDesktop;

interface Own { file: MenuEntry[]; playback: MenuEntry[]; view: MenuEntry[]; settings: MenuEntry; quit: MenuEntry }

/** The menus every Mac app has, with the entries of this one in their places. */
export function macMenus(t: TFunction, own: Own, { fullscreen, dialogOpen, onError }: { fullscreen: boolean; dialogOpen: boolean; onError: (error: unknown) => void }): BarMenu[] {
  // The menu bar stays while the window is closed or in the Dock, and while a dialog covers it.
  const inWindow = (entry: MenuEntry): MenuEntry => ({ ...entry, disabled: entry.disabled || dialogOpen, action: () => { api.bringToFront().then(entry.action).catch(onError); } });
  const system = (item: string & PredefinedMenuItemOptions['item'], separator = false): SystemEntry => ({ id: item, label: t(`menuBar.${item}`), system: item, separator });
  return [
    { id: 'app', label: t('app.productName'), entries: [
      { id: 'About', label: t('menuBar.About'), system: { About: null } },
      { ...inWindow(own.settings), label: t('menuBar.settings'), binding: 'Ctrl+Comma' },
      system('Services', true), system('Hide', true), system('HideOthers'), system('ShowAll'),
      // The app itself answers this one, even if the page should ever hang.
      { ...own.quit, label: t('menuBar.quit'), action: undefined },
    ] },
    { id: 'file', label: t('menuBar.file'), entries: [...own.file.map(inWindow), system('CloseWindow', true)] },
    // Without these entries the keys for them do nothing in a text field.
    { id: 'edit', label: t('menuBar.edit'), entries: [system('Undo'), system('Redo'), system('Cut', true), system('Copy'), system('Paste'), system('SelectAll')] },
    { id: 'playback', label: t('native.playback'), entries: own.playback },
    // An entry that says "hide" or "show" needs no tick here.
    { id: 'view', label: t('menuBar.view'), entries: [...own.view.map(entry => inWindow({ ...entry, checked: undefined })), { ...system('Fullscreen', true), label: t(fullscreen ? 'window.exitFullscreen' : 'window.fullscreen') }] },
    // Under this name Tauri tells macOS that it is the menu for windows.
    { id: '__tauri_window_menu__', label: t('menuBar.window'), entries: [system('Minimize'), system('Maximize'), system('BringAllToFront', true)] },
  ];
}

type Shown = { item: MenuItem | CheckMenuItem | PredefinedMenuItem | Submenu; entry: MenuEntry };
const shown = new Map<string, Shown>();
let wanted: BarMenu[] = [];
let work: Promise<void> | undefined;

const entries = () => wanted.flatMap(menu => menu.entries as MenuEntry[]);

function choose(id: string, onError: (error: unknown) => void) {
  const known = shown.get(id);
  // macOS turns the tick over by itself.
  if (known && known.entry.checked !== undefined) known.entry = { ...known.entry, checked: !known.entry.checked };
  entries().find(entry => entry.id === id)?.action?.();
  update(onError);
}

async function build(onError: (error: unknown) => void) {
  const { CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu } = await import('@tauri-apps/api/menu');
  const bar: Submenu[] = [];
  for (const menu of wanted) {
    const items: (MenuItem | CheckMenuItem | PredefinedMenuItem)[] = [];
    for (const entry of menu.entries) {
      if (entry.separator && items.length) items.push(await PredefinedMenuItem.new({ item: 'Separator' }));
      let item: MenuItem | CheckMenuItem | PredefinedMenuItem;
      if ('system' in entry) item = await PredefinedMenuItem.new({ item: entry.system, text: entry.label });
      else {
        const options = { id: entry.id, text: entry.label, enabled: !entry.disabled, accelerator: menuAccelerator(entry.binding), ...(entry.action && { action: () => choose(entry.id, onError) }) };
        item = entry.checked === undefined ? await MenuItem.new(options) : await CheckMenuItem.new({ ...options, checked: entry.checked });
      }
      items.push(item);
      shown.set(entry.id, { item, entry });
    }
    const item = await Submenu.new({ id: menu.id, text: menu.label, items });
    bar.push(item);
    shown.set(menu.id, { item, entry: { id: menu.id, label: menu.label } });
  }
  await (await Menu.new({ items: bar })).setAsAppMenu();
}

/** Changes only what differs. A menu bar that is replaced closes while somebody has a menu open. */
function update(onError: (error: unknown) => void) {
  work = (work ?? build(onError)).then(async () => {
    for (const entry of [...wanted as { id: string; label: string }[], ...entries()] as MenuEntry[]) {
      const known = shown.get(entry.id);
      if (!known) continue;
      const { item, entry: before } = known;
      known.entry = entry;
      if (before.label !== entry.label) await item.setText(entry.label);
      if (!!before.disabled !== !!entry.disabled) await (item as MenuItem).setEnabled(!entry.disabled);
      if (before.binding !== entry.binding) await (item as MenuItem).setAccelerator(menuAccelerator(entry.binding) ?? null);
      if (before.checked !== entry.checked) await (item as CheckMenuItem).setChecked(!!entry.checked);
    }
  }).catch(onError);
}

/** Puts the menus into the menu bar of a Mac and keeps them up to date. */
export function useMenuBar(menus: BarMenu[] | null, onError: (error: unknown) => void) {
  const state = menus && JSON.stringify(menus);
  useEffect(() => { if (menus) wanted = menus; });
  useEffect(() => { if (state) update(onError); }, [state]);
}

/** Only a Mac needs to know: elsewhere a dialog also covers the menus. */
export function useDialogOpen(): boolean {
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (!inMenuBar) return;
    const observer = new MutationObserver(() => setOpen(!!document.querySelector('[aria-modal="true"]')));
    observer.observe(document.body, { childList: true, subtree: true });
    return () => observer.disconnect();
  }, []);
  return open;
}
