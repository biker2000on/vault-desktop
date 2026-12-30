// The window's side of the Rust commands. Hidden values arrive as HELD and stay in Rust until asked for.
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { Op } from './changes'
import { derive, type Account, type Engine, type Item, type Line, type Org, type Place, type Send, type SendDraft } from './types'

export const native = '__TAURI_INTERNALS__' in window
export const HELD = '\u0001held'

interface RawAccount { id: string; name: string; email: string; server: string; line: Line; engine: Engine }
interface RawItem extends Omit<Item, 'acc' | 'created' | 'changed' | 'deleted' | 'history'> { created: string; changed: string; deleted: string | null; history: { value: string; until: string }[] }
interface View { orgs: { id: string; name: string; role: 'admin' | 'member'; canAdd?: boolean }[]; places: { id: string; kind: 'folder' | 'col'; owner: string | null; path: string; readOnly: boolean; manage?: boolean }[]; items: RawItem[]; sends: Omit<Send, 'acc'>[]; premium: boolean }
type RawReply = { state: 'open'; vault: View } | { state: 'code'; kind: 'twostep' | 'device' } | { state: 'method' }
export interface Vault { orgs: Org[]; places: Place[]; items: Item[]; sends: Send[]; premium: boolean }
export type Reply = { state: 'open'; vault: Vault } | Exclude<RawReply, { state: 'open' }>
export interface EngineInfo { name: Engine; caps: { collections: boolean; write: boolean }; version: string | null; problem: string | null }
/** `old`: set up by an earlier version. */
export type TyperState = 'on' | 'old' | 'off'
export type PasskeyState = 'unsupported' | 'off' | 'moved' | 'waiting' | 'on'
/** A Windows passkey request that needs a person: to unlock a vault, choose a passkey, or choose where a new one goes. */
export interface PasskeyPrompt { id: string; stage: 'unlock' | 'pick' | 'save'; rp: string; user: string; accounts: string[]; options: { acc: string; item: string; user: string }[] }
/** One end of a synced pair. The id is the vault's own, without the account in front. */
export interface PairSide { acc: string; kind: 'folder' | 'col'; place: string }
type AgentUse = 'request' | 'connect' | 'run' | 'login' | 'import' | 'switch' | 'move' | 'clean' | 'fnox' | 'browser'
export interface AgentKey { acc: string; item: string; field: string; name: string }
/** An agent that waits for a person: to unlock a vault, or to allow something. */
export interface AgentPrompt { id: string; stage: 'unlock' | 'allow'; who: string; /** The virtual machine it comes from, or nothing. */ vm: string; kind: AgentUse; target: string; detail: string; open: boolean; once: boolean; /** Windows Hello confirms the answer. */ hello: boolean; accounts: string[]; keys: AgentKey[]; entries: { name: string; title: string; /** Items that hold the key already. */ have: { name: string; place: string; shared: boolean }[]; pick: number | null; notes: string[]; twin: string | null; /** For many files at once. */ file: string; into: string; copy: boolean }[]; /** Locked vaults an import couldn't look through. */ unchecked: string[] }
export interface AgentEvent { at: number; who: string; kind: AgentUse; target: string; keys: AgentKey[]; how: 'allowed' | 'rule' | 'quiet' | 'declined' }
/** What agents may use: a place with all that's in it, or one item. */
export interface AgentSide { acc: string; kind: 'folder' | 'col' | 'item'; place: string }
/** How to ask before agents use it. */
export type AgentAsk = 'hello' | 'click' | 'quiet'
/** A paired virtual machine, and what it may use out of what agents may. */
export interface AgentVm { id: string; name: string; at: number; places: AgentSide[]; /** "Don't ask" counts for it too. */ quiet: boolean }
export interface AgentItem { acc: string; item: string; ask: AgentAsk; own: boolean; /** Not when it asks for the master password or hides its password. */ usable: boolean }
export interface AgentState { vms: AgentVm[]; pairing: { code: string; name: string; left: number } | null; on: boolean; /** `ask` is null while the vault is locked. */ places: (AgentSide & { ask: AgentAsk | null })[]; /** Every item agents can reach. `own` when it is on the list itself, not only through a folder. */ items: AgentItem[]; unsaved: Record<string, string>; program: string; moved: boolean; log: AgentEvent[]; rules: { vm: string | null; id: string; kind: AgentUse; target: string; keys: AgentKey[]; at: number }[]; live: { id: string; kind: AgentUse; who: string; target: string; keys: AgentKey[]; at: number }[] }
export interface Pair { id: string; sides: [PairSide, PairSide]; items: number; last: number; problem: string | null; waiting: number }
type Two = [number, number]
/** In every pair of numbers, the first is what arrives in the first side. */
export interface PairReport { copied: Two; updated: Two; moved: Two; trashed: Two; matched: number; clashes: string[]; skipped: number; files: number; waiting: number; problem: string | null }
export interface At { acc: string; item: string }
export interface Health { weak: (At & { score: number })[]; reused: At[][]; open: At[]; checked: number; skipped: number }
export interface Preview { source: string; sealed: boolean; total: number; doubles: number; unsure: number; folders: number; left: number }
export type ExportKind = 'protected' | 'json' | 'csv'
export type AliasService = 'addy' | 'simplelogin' | 'duck' | 'relay' | 'forwardemail' | 'fastmail'
export interface BrowserState { on: boolean; folder: string; firefoxFolder: string; browsers: { id: string; name: string; at: number }[] }
/** Logins that look like the same one, the best to keep first. */
export interface Twins { acc: string; items: string[]; same: boolean; clash: string | null }
export interface Newer { version: string; url: string; scoop: boolean }
export type Typed = 'username' | 'password' | 'totp' | 'login'
export interface Boot { accounts: Account[]; engines: EngineInfo[] }

const account = (a: RawAccount): Account => ({ ...a, locked: true, synced: 0 })
const when = (s: string) => Date.parse(s) || 0

function toItem(acc: string, i: RawItem): Item {
  const id = (x: string) => `${acc}:${x}`, maybe = (x: string | null) => (x ? id(x) : null)
  return derive({ ...i, id: id(i.id), acc, folder: maybe(i.folder), org: maybe(i.org), cols: i.cols.map(id), created: when(i.created), changed: when(i.changed), deleted: i.deleted ? when(i.deleted) : null, history: i.history.map((h) => ({ value: h.value, until: when(h.until) })) })
}
/** Two accounts can share an organization, so ids are made unique by putting the account in front. */
export function toVault(acc: string, v: View): Vault {
  const id = (x: string) => `${acc}:${x}`
  const known = new Set(v.orgs.map((o) => o.id))
  // An item or collection can name an organization that was not listed, for example a suspended one.
  const lost = [...new Set([...v.items.map((i) => i.org), ...v.places.map((p) => p.owner)])].filter((o): o is string => !!o && !known.has(o))
  return {
    orgs: [...v.orgs, ...lost.map((o) => ({ id: o, name: 'Unknown organization', role: 'member' as const }))].map((o) => ({ ...o, id: id(o.id), acc })),
    places: v.places.map((p) => ({ id: id(p.id), kind: p.kind, owner: p.kind === 'folder' ? acc : id(p.owner ?? ''), path: p.path, readOnly: p.readOnly, manage: p.manage })),
    items: v.items.map((i) => toItem(acc, i)),
    sends: (v.sends ?? []).map((x) => ({ ...x, acc })),
    premium: !!v.premium,
  }
}
const reply = (id: string, r: RawReply): Reply => (r.state === 'open' ? { state: 'open', vault: toVault(id, r.vault) } : r)
type RawChange = { vault: View; made: Record<string, string>; error: string | null }
const changed = (id: string, r: RawChange) => ({ vault: toVault(id, r.vault), made: new Map(Object.entries(r.made).map(([k, v]) => [`${id}:${k}`, `${id}:${v}`])), error: r.error })
const at = (i: Item) => ({ id: i.acc, item: i.id.slice(i.acc.length + 1) })

export const live = {
  boot: async (): Promise<Boot> => { const b = await invoke<Omit<Boot, 'accounts'> & { accounts: RawAccount[] }>('boot'); return { ...b, accounts: b.accounts.map(account) } },
  add: async (name: string, email: string, server: string, line: Line, engine: Engine) => account(await invoke<RawAccount>('add_account', { name, email, server, line, engine })),
  setEngine: (id: string, engine: Engine) => invoke<void>('set_engine', { id, engine }),
  remove: (id: string) => invoke<void>('remove_account', { id }),
  unlock: async (id: string, password: string, method: number | null) => reply(id, await invoke<RawReply>('unlock', { id, password, method })),
  answer: async (id: string, code: string) => reply(id, await invoke<RawReply>('answer', { id, code })),
  cancel: (id: string) => invoke<void>('cancel', { id }),
  sync: async (id: string) => toVault(id, await invoke<View>('sync', { id })),
  /** Saves changes and returns the vault as it is afterwards, with the real ids of new folders. */
  change: async (id: string, ops: Op[]) => changed(id, await invoke<RawChange>('change', { id, ops })),
  /** Adds an item, or saves changes to one. Values still marked HELD stay as they are. A new item's id comes back as `new`. */
  saveItem: async (d: Item, isNew: boolean) => {
    const raw = (x: string) => x.slice(d.acc.length + 1), data = Object.fromEntries(Object.entries(d.data).filter(([k]) => !['expires', 'fullName', 'address'].includes(k)))
    const draft = { type: d.type, name: d.name, data, uris: d.uris, notes: d.notes, fields: d.fields.map((f) => ({ from: f.from ?? null, name: f.name, value: f.value, kind: f.kind ?? (f.hidden ? 1 : 0) })), folder: d.folder && raw(d.folder), fav: d.fav, org: d.org && raw(d.org), cols: d.cols.map(raw), rev: d.rev ?? '' }
    return changed(d.acc, await invoke<RawChange>('save_item', { id: d.acc, item: isNew ? null : raw(d.id), draft }))
  },
  /** Copies items to another vault or organization. Without `keep`, originals go to the trash once their copies are checked. */
  transfer: async (from: string, ids: string[], to: string, at: { folder: string | null; org: string | null; cols: string[] }, keep: boolean) => {
    const raw = (acc: string, x: string) => x.slice(acc.length + 1)
    const r = await invoke<{ from: View | null; to: View; made: Record<string, string>; trashed: boolean; error: string | null }>('transfer', { from, ids: ids.map((x) => raw(from, x)), to, keep, at: { folder: at.folder && raw(to, at.folder), org: at.org && raw(to, at.org), cols: at.cols.map((c) => raw(to, c)) } })
    return { from: r.from && toVault(from, r.from), to: toVault(to, r.to), made: new Map(Object.entries(r.made).map(([k, v]) => [`${from}:${k}`, `${to}:${v}`])), trashed: r.trashed, error: r.error }
  },
  /** Opens an item that asks for the master password again. It closes when another one is opened, or after a change. */
  openItem: async (i: Item, password: string) => toItem(i.acc, await invoke<RawItem>('item_open', { ...at(i), password })),
  closeItem: (acc: string) => invoke<void>('item_close', { id: acc }),
  /** Null when no place was chosen. */
  fileSave: (i: Item, file: string) => invoke<string | null>('file_save', { ...at(i), file }),
  fileAdd: async (i: Item) => { const r = await invoke<{ name: string; changed: RawChange } | null>('file_add', at(i)); return r && { name: r.name, ...changed(i.acc, r.changed) } },
  fileRemove: async (i: Item, file: string) => changed(i.acc, await invoke<RawChange>('file_remove', { ...at(i), file })),
  sendPick: () => invoke<{ name: string; size: number } | null>('send_pick'),
  sendSave: async (acc: string, old: Send | null, draft: SendDraft, withFile: boolean) => { const r = await invoke<RawChange>('send_save', { id: acc, send: old?.id ?? null, revision: old?.revisionDate ?? null, draft, withFile }); return { ...changed(acc, r), id: old?.id ?? r.made.new } },
  sendText: (x: Send) => invoke<string>('send_text', { id: x.acc, send: x.id }),
  sendCopy: (acc: string, send: string) => invoke<void>('send_copy', { id: acc, send }),
  startsWithWindows: () => invoke<boolean>('starts_with_windows'),
  startWithWindows: (on: boolean) => invoke<boolean>('start_with_windows', { on }),
  health: () => invoke<Health>('health_check'),
  leaks: () => invoke<(At & { count: number })[]>('health_leaks'),
  exportVault: (id: string, how: ExportKind, password: string, filePassword: string) => invoke<{ name: string; items: number; left: number } | null>('export_vault', { id, how, password, filePassword }),
  importRead: (id: string) => invoke<Preview | null>('import_read', { id }),
  importUnlock: (id: string, password: string) => invoke<Preview>('import_unlock', { id, password }),
  importRun: async (id: string, doubles: boolean) => { const r = await invoke<{ added: number; wanted: number; changed: RawChange }>('import_run', { id, doubles }); return { ...changed(id, r.changed), added: r.added, wanted: r.wanted } },
  importCancel: () => invoke<void>('import_cancel'),
  aliasMake: (wish: { service: AliasService; acc: string; item: string; server: string; domain: string; site: string }) => invoke<string>('alias_make', { wish }),
  browserState: () => invoke<BrowserState>('browser_state'),
  browserSet: (on: boolean) => invoke<void>('browser_set', { on }),
  browserForget: (id: string) => invoke<void>('browser_forget', { id }),
  browserFolder: (firefox: boolean) => invoke<void>('browser_folder', { firefox }),
  /** Types a value where the person clicks next. False when they pressed Esc or took too long. */
  typeAtClick: (i: Item, what: Typed, plain: boolean) => invoke<boolean>('type_at_click', { ...at(i), what, plain }),
  /** The vaults that open with Windows Hello. */
  helloState: () => invoke<string[]>('hello_state'),
  /** With a password it is turned on, with null it is turned off. */
  helloSet: (id: string, password: string | null) => invoke<void>('hello_set', { id, password }),
  helloUnlock: async (id: string) => reply(id, await invoke<RawReply>('hello_unlock', { id })),
  /** The shortcut that opens the search box over other apps, or null for none. */
  quickSet: (keys: string | null) => invoke<void>('quick_set', { keys }),
  onQuickUsed: (f: () => void) => listen('used', f),
  onQuickShow: (f: (item: string) => void) => listen<{ acc: string; item: string }>('show', (e) => f(`${e.payload.acc}:${e.payload.item}`)),
  onOpened: (f: (acc: string, vault: Vault) => void) => listen<{ acc: string; vault: View }>('opened', (e) => f(e.payload.acc, toVault(e.payload.acc, e.payload.vault))),
  updateCheck: () => invoke<Newer | null>('update_check'),
  dupesPicked: (id: string, items: string[]) => invoke<Twins>('dupes_picked', { id, items }),
  passkeyDrop: async (i: Item, key: string) => changed(i.acc, await invoke<RawChange>('passkey_drop', { ...at(i), key })),
  dupes: () => invoke<Twins[]>('dupes_find'),
  dupesMerge: async (id: string, keep: string, others: string[]) => changed(id, await invoke<RawChange>('dupes_merge', { id, keep, others })),
  typerState: () => invoke<TyperState>('typer_state'),
  typerSet: (on: boolean) => invoke<TyperState>('typer_set', { on }),
  passkeysState: () => invoke<PasskeyState>('passkeys_state'),
  passkeysSet: (on: boolean) => invoke<PasskeyState>('passkeys_set', { on }),
  passkeysSettings: () => invoke<void>('passkeys_settings'),
  openWebsite: (url: string) => invoke<void>('open_website', { url }),
  passkeyPrompt: () => invoke<PasskeyPrompt | null>('passkey_prompt'),
  passkeyAnswer: (id: string, answer: { acc: string; item: string | null } | null) => invoke<void>('passkey_answer', { id, answer }),
  onPasskey: (f: (p: PasskeyPrompt | null) => void) => listen<PasskeyPrompt | null>('passkey', (e) => f(e.payload)),
  /** Things Rust did without being asked by the window, such as saving a new passkey. */
  onNews: (f: (text: string | null, acc: string | null, vault: Vault | null, pair: boolean) => void) => listen<{ text: string | null; acc: string | null; vault: View | null; pair: boolean }>('news', ({ payload: n }) => f(n.text, n.acc, n.acc && n.vault ? toVault(n.acc, n.vault) : null, n.pair)),
  agentsState: () => invoke<AgentState>('agents_state'),
  agentsSet: (on: boolean) => invoke<void>('agents_set', { on }),
  /** Lets agents use a folder or collection and everything below it, or one item, or stops that. */
  agentsShare: (side: AgentSide, on: boolean) => invoke<void>('agents_share', { side, on }),
  agentsAsk: (sides: AgentSide[], ask: AgentAsk) => invoke<void>('agents_ask', { sides, ask }),
  agentsUnshare: (sides: AgentSide[]) => invoke<void>('agents_unshare', { sides }),
  agentsDropRule: (id: string) => invoke<void>('agents_drop_rule', { id }),
  agentsStop: (id: string) => invoke<void>('agents_stop', { id }),
  vmPair: (name: string) => invoke<void>('vm_pair', { name }),
  vmCancel: () => invoke<void>('vm_cancel'),
  vmShare: (id: string, side: AgentSide, on: boolean) => invoke<void>('vm_share', { id, side, on }),
  vmQuiet: (id: string, on: boolean) => invoke<void>('vm_quiet', { id, on }),
  vmForget: (id: string) => invoke<void>('vm_forget', { id }),
  agentPrompt: () => invoke<AgentPrompt | null>('agent_prompt'),
  /** `how` is once, session or always; for an import it says what to save and where. */
  agentAnswer: (id: string, how: string | null) => invoke<void>('agent_answer', { id, how }),
  onAgent: (f: (p: AgentPrompt | null) => void) => listen<AgentPrompt | null>('agent', (e) => f(e.payload)),
  pairs: () => invoke<Pair[]>('pairs'),
  pairPreview: (sides: [PairSide, PairSide]) => invoke<PairReport>('pair_preview', { sides }),
  pairAdd: (sides: [PairSide, PairSide]) => invoke<string>('pair_add', { sides }),
  /** `sure` allows deletions that would otherwise wait for a person. */
  pairRun: (id: string, sure = false) => invoke<PairReport>('pair_run', { id, sure }),
  pairRemove: (id: string) => invoke<void>('pair_remove', { id }),
  /** Whether closing the window leaves the app running in the tray. */
  stayInTray: (on: boolean) => invoke<void>('stay_in_tray', { on }),
  /** "Lock all vaults" in the tray menu. */
  onLock: (f: () => void) => listen('lock', f),
  lock: (ids: string[]) => invoke<void>('lock', { ids }),
  reveal: (i: Item, key: string) => invoke<string>('reveal', { ...at(i), key }),
  code: (i: Item) => invoke<{ code: string; left: number }>('code', at(i)),
  copyHeld: (i: Item, key: string, clearAfter: number) => invoke<void>('copy_held', { ...at(i), key, clearAfter }),
}
