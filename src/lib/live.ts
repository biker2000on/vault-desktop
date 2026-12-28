// The window's side of the Rust commands. Hidden values arrive as HELD and stay in Rust until asked for.
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { Op } from './changes'
import { derive, type Account, type Engine, type Item, type Line, type Org, type Place } from './types'

export const native = '__TAURI_INTERNALS__' in window
export const HELD = '\u0001held'

interface RawAccount { id: string; name: string; email: string; server: string; line: Line; engine: Engine }
interface RawItem extends Omit<Item, 'acc' | 'created' | 'changed' | 'deleted' | 'history'> { created: string; changed: string; deleted: string | null; history: { value: string; until: string }[] }
interface View { orgs: { id: string; name: string; role: 'admin' | 'member'; canAdd?: boolean }[]; places: { id: string; kind: 'folder' | 'col'; owner: string | null; path: string; readOnly: boolean; manage?: boolean }[]; items: RawItem[] }
type RawReply = { state: 'open'; vault: View } | { state: 'code'; kind: 'twostep' | 'device' } | { state: 'method' }
export interface Vault { orgs: Org[]; places: Place[]; items: Item[] }
export type Reply = { state: 'open'; vault: Vault } | Exclude<RawReply, { state: 'open' }>
export interface EngineInfo { name: Engine; caps: { collections: boolean; write: boolean }; version: string | null; problem: string | null }
export type PasskeyState = 'unsupported' | 'off' | 'waiting' | 'on'
/** A Windows passkey request that needs a person: to unlock a vault, choose a passkey, or choose where a new one goes. */
export interface PasskeyPrompt { id: string; stage: 'unlock' | 'pick' | 'save'; rp: string; user: string; accounts: string[]; options: { acc: string; item: string; user: string }[] }
/** One end of a synced pair. The id is the vault's own, without the account in front. */
export interface PairSide { acc: string; kind: 'folder' | 'col'; place: string }
type AgentUse = 'request' | 'connect' | 'run' | 'login' | 'import' | 'switch' | 'fnox'
export interface AgentKey { acc: string; item: string; field: string; name: string }
/** An agent that waits for a person: to unlock a vault, or to allow something. */
export interface AgentPrompt { id: string; stage: 'unlock' | 'allow'; who: string; kind: AgentUse; target: string; detail: string; open: boolean; once: boolean; accounts: string[]; keys: AgentKey[]; entries: { name: string; title: string }[] }
export interface AgentEvent { at: number; who: string; kind: AgentUse; target: string; keys: AgentKey[]; how: 'allowed' | 'rule' | 'declined' }
/** What agents may use: a place with all that's in it, or one item. */
export interface AgentSide { acc: string; kind: 'folder' | 'col' | 'item'; place: string }
export interface AgentState { on: boolean; places: AgentSide[]; unsaved: Record<string, string>; program: string; log: AgentEvent[]; rules: { id: string; kind: AgentUse; target: string; keys: AgentKey[]; at: number }[]; live: { id: string; kind: AgentUse; who: string; target: string; keys: AgentKey[]; at: number }[] }
export interface Pair { id: string; sides: [PairSide, PairSide]; items: number; last: number; problem: string | null; waiting: number }
type Two = [number, number]
/** In every pair of numbers, the first is what arrives in the first side. */
export interface PairReport { copied: Two; updated: Two; moved: Two; trashed: Two; matched: number; clashes: string[]; skipped: number; files: number; waiting: number; problem: string | null }
export interface Boot { accounts: Account[]; engines: EngineInfo[] }

const account = (a: RawAccount): Account => ({ ...a, locked: true, synced: 0 })
const when = (s: string) => Date.parse(s) || 0

/** Two accounts can share an organization, so ids are made unique by putting the account in front. */
export function toVault(acc: string, v: View): Vault {
  const id = (x: string) => `${acc}:${x}`, maybe = (x: string | null) => (x ? id(x) : null)
  const known = new Set(v.orgs.map((o) => o.id))
  // An item or collection can name an organization that was not listed, for example a suspended one.
  const lost = [...new Set([...v.items.map((i) => i.org), ...v.places.map((p) => p.owner)])].filter((o): o is string => !!o && !known.has(o))
  return {
    orgs: [...v.orgs, ...lost.map((o) => ({ id: o, name: 'Unknown organization', role: 'member' as const }))].map((o) => ({ ...o, id: id(o.id), acc })),
    places: v.places.map((p) => ({ id: id(p.id), kind: p.kind, owner: p.kind === 'folder' ? acc : id(p.owner ?? ''), path: p.path, readOnly: p.readOnly, manage: p.manage })),
    items: v.items.map((i) => derive({ ...i, id: id(i.id), acc, folder: maybe(i.folder), org: maybe(i.org), cols: i.cols.map(id), created: when(i.created), changed: when(i.changed), deleted: i.deleted ? when(i.deleted) : null, history: i.history.map((h) => ({ value: h.value, until: when(h.until) })) })),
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
  agentsDropRule: (id: string) => invoke<void>('agents_drop_rule', { id }),
  agentsStop: (id: string) => invoke<void>('agents_stop', { id }),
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
