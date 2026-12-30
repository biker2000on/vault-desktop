import { demo } from './demo'
import { buildTree, join, leaf, parent, planMove, within, type Node, type Plan } from './places'
import { parseQuery, score, type Doc } from './search'
import { totp } from './totp'
import { webUrl } from './web'
import { HELD, live, native, type AgentPrompt, type AgentSide, type AgentState, type EngineInfo, type Pair, type PairReport, type PairSide, type PasskeyPrompt, type Reply, type Vault, type Newer, type Typed } from './live'
import { compare, invert, relabel, snap, toOps, type Op, type Patch, type Snap } from './changes'
import { derive, type Account, type Engine, type Item, type ItemType, type Org, type Place, type Scope, type Send, type SendDraft } from './types'

export type SortKey = 'name' | 'user' | 'where' | 'changed'
export interface Dest { kind: 'nofolder' | 'folder' | 'col'; owner: string; path: string }
export interface Stop { scope: Scope; label: string }
export interface MenuEntry { label: string; run?: () => void; keys?: string; danger?: boolean; disabled?: boolean; sep?: boolean }
export type Dialog =
  | { kind: 'restructure'; title: string; place: 'folder' | 'col'; plan: Plan; apply: () => void }
  | { kind: 'deletePlace'; place: 'folder' | 'col'; owner: string; path: string }
  | { kind: 'move'; ids: string[]; dest: Dest | null }
  | { kind: 'movePlace'; place: 'folder' | 'col'; owner: string; path: string }
  | { kind: 'purge'; ids: string[] }
  | { kind: 'discard'; next: () => void }
  | { kind: 'addAccount' } | { kind: 'settings'; at?: string } | { kind: 'shortcuts' } | { kind: 'generator' } | { kind: 'sends' } | { kind: 'health' } | { kind: 'dupes'; acc?: string; items?: string[] } | { kind: 'update' } | { kind: 'hello'; acc: string } | { kind: 'agentSetup'; item: Item } | { kind: 'pair'; from: Place }
export interface TreeEdit { mode: 'new' | 'rename'; place: 'folder' | 'col'; owner: string; path: string }
export type Drag = { kind: 'items'; ids: string[] } | { kind: 'place'; place: 'folder' | 'col'; owner: string; path: string }

export const scopeKey = (s: Scope) => JSON.stringify(s)
export const s = (n: number, word: string, many = word + 's') => `${n.toLocaleString()} ${n === 1 ? word : many}`
const PREFS = 'vault-desktop-prefs'
const MODE = 'vault-desktop-demo'
/** Real vaults need the native app. A browser, or the native app in demo mode, uses synthetic data. */
const real = native && !localStorage.getItem(MODE)
const fresh = () => { const d = demo(); d.items.forEach(derive); return d }
const start = real ? { accounts: [], orgs: [], places: [], items: [] } : fresh()

class Store {
  readonly real = real
  readonly native = native
  booted = $state(!real)
  problem = $state<string | null>(null)
  engines = $state<EngineInfo[]>([])
  saving = $state(false)
  accounts = $state<Account[]>(start.accounts)
  orgs = $state<Org[]>(start.orgs)
  places = $state<Place[]>(start.places)
  items = $state<Item[]>(start.items)
  sends = $state<Send[]>([])
  /** Vaults that may store files. */
  premium = $state<Record<string, boolean>>({})

  scope = $state<Scope>({ kind: 'all' })
  deep = $state(true)
  query = $state('')
  type = $state<ItemType | ''>('')
  sort = $state<{ key: SortKey; dir: 1 | -1 }>({ key: 'name', dir: 1 })
  /** Text searches rank by relevance until a column is chosen. */
  best = $state(true)
  ranked = $derived.by(() => this.best && this.parsed.terms.length > 0)
  resume = $state<string | null>(null)
  sel = $state<string[]>([])
  active = $state<string | null>(null)
  /** The item whose master password question was answered, as it is when closed. */
  private shut: Item | null = null
  private anchor: string | null = null

  open = $state<Record<string, boolean>>({ 'v:personal': true, 'v:work': true, 'v:club': true, 'folder:personal:Home': true, 'col:org-lark:Infrastructure': true })
  edit = $state<TreeEdit | null>(null)
  draft = $state<{ item: Item; isNew: boolean; orig: string; error?: string } | null>(null)
  dialog = $state<Dialog | null>(null)
  menu = $state<{ x: number; y: number; entries: MenuEntry[] } | null>(null)
  drag = $state<Drag | null>(null)
  palette = $state(false)
  passkey = $state<PasskeyPrompt | null>(null)
  agent = $state<AgentPrompt | null>(null)
  agents = $state<AgentState | null>(null)
  narrowNav = $state(false)
  toast = $state<{ id: number; text: string; undo?: boolean; until?: number } | null>(null)
  syncing = $state<string[]>([])
  prefs = $state({ theme: 'system' as 'system' | 'light' | 'dark', compact: false, clearAfter: 30, lockAfter: 15, tray: true, quick: 'Ctrl+Shift+Space' as string | null, typeAs: 'keys' as 'keys' | 'text', updates: true, side: 292, detail: 420 })
  /** Vaults that open with Windows Hello. */
  hello = $state<string[]>([])
  update = $state<Newer | null>(null)
  /** Goes up when the search box over other apps was used, which counts as using this one. */
  used = $state(0)
  pairs = $state<Pair[]>([])
  /** The pair being synced now. */
  pairing = $state<string | null>(null)
  private pairTimer = 0
  private saved: { text: string; patches: Patch[] }[] = []
  private undoStack: { text: string; places: Place[]; items: Item[]; open: Record<string, boolean>; scope: Scope }[] = []
  private toastTimer = 0

  constructor() {
    try { Object.assign(this.prefs, JSON.parse(localStorage.getItem(PREFS) ?? '{}')) } catch { /* first run */ }
    if (native) { void live.stayInTray(this.prefs.tray); void live.onLock(() => this.lockAll()) }
  }
  async boot() {
    if (!this.real || this.booted) return
    try { const b = await live.boot(); this.accounts = b.accounts; this.engines = b.engines } catch (e) { this.problem = String(e) }
    this.booted = true
    void this.setQuick(this.prefs.quick, true)
    void this.lookForUpdate()
    setInterval(() => void this.lookForUpdate(), 24 * 3600_000)
    try {
      this.hello = await live.helloState()
      await live.onQuickUsed(() => this.used++)
      await live.onQuickShow((id) => { const i = this.itemById.get(id); this.dialog = null; this.palette = false; if (i) this.showItem(i) })
      await live.onOpened((acc, vault) => { if (this.accounts.some((a) => a.id === acc)) { this.used++; this.fill(acc, vault); this.unlock(acc); void this.sync([acc], true) } })
      await live.onPasskey((p) => { this.passkey = p; if (p) this.menu = null })
      await live.onNews((text, acc, vault, pair) => {
        if (acc && vault && this.accounts.some((a) => a.id === acc && !a.locked)) this.fill(acc, vault, pair)
        if (text) this.say(text)
        void this.loadAgents()
      })
      await live.onAgent((p) => { this.agent = p; if (p) this.menu = null })
      await this.loadAgents()
      this.agent = await live.agentPrompt()
      this.pairs = await live.pairs()
      // Changes made on a phone or in a browser only show up after a sync.
      setInterval(() => { const ids = [...new Set([...this.pairs.filter(this.ready).flatMap((p) => p.sides.map((x) => x.acc)), ...(this.agents?.on ? this.accounts.filter((a) => !a.locked).map((a) => a.id) : [])])]; if (ids.length && !this.saving) void this.sync(ids, true) }, 10 * 60000)
      // Windows may have opened the app for a request that is already waiting.
      this.passkey = await live.passkeyPrompt()
    } catch (e) { this.problem = String(e) }
    if (this.accounts.length === 1) this.go({ kind: 'vault', acc: this.accounts[0].id })
  }
  setDemo(on: boolean) { this.lockAll(); if (on) localStorage.setItem(MODE, '1'); else localStorage.removeItem(MODE); location.reload() }
  private info = (acc: string) => this.engines.find((e) => e.name === this.acc(acc)?.engine)
  problemWith = (acc: string) => this.problem ?? this.info(acc)?.problem ?? null
  canWrite = (acc: string) => !this.real || !!this.info(acc)?.caps.write
  /** Every change asks this first. */
  blocked(accs: string[]): boolean {
    if (!this.real) return false
    const no = accs.find((a) => !this.canWrite(a))
    if (no) this.say(`${this.acc(no).name} is read-only through bw. Switch it to rbw in Settings to make changes.`)
    else if (this.saving) this.say('Still saving the last change')
    else return false
    return true
  }
  private accsOf = (ids: string[]) => [...new Set(ids.map((id) => this.itemById.get(id)?.acc).filter((a): a is string => !!a))]
  async setEngine(id: string, engine: Engine) {
    if (this.acc(id).engine === engine) return
    this.lock(id)
    try { await live.setEngine(id, engine); this.acc(id).engine = engine; this.say(`${this.acc(id).name} now uses ${engine}. Unlock it again.`) } catch (e) { this.say(String(e)) }
  }
  /** Returns why the shortcut can't be used, if it can't. */
  async setQuick(keys: string | null, quiet = false): Promise<string | null> {
    let bad: string | null = null
    try { await live.quickSet(keys) } catch (e) { bad = String(e); if (quiet) this.say(`Quick search: ${bad}`) }
    if (!quiet && !bad) { this.prefs.quick = keys; this.savePrefs() }
    else if (!quiet) void live.quickSet(this.prefs.quick).catch(() => {})
    return bad
  }
  async lookForUpdate() { if (!this.real || !this.prefs.updates) { this.update = null; return } try { this.update = await live.updateCheck() } catch { /* offline, so the next day will do */ } }
  /** Turns opening with Windows Hello on or, without a password, off. Returns why it failed, if it did. */
  async setHello(acc: string, password: string | null): Promise<string | null> {
    try { await live.helloSet(acc, password); return null } catch (e) { return String(e) } finally { this.hello = await live.helloState() }
  }
  /** Minimizes this window and types where the person clicks next. */
  async typeAtClick(i: Item, what: Typed) {
    try { this.say((await live.typeAtClick(i, what, this.prefs.typeAs === 'text')) ? 'Typed' : 'Nothing was typed') } catch (e) { this.say(String(e)) }
  }
  typeMenu(x: number, y: number, i: Item) { this.menu = { x, y, entries: this.typeEntries(i) } }
  typeEntries(i: Item): MenuEntry[] {
    const d = i.data, one = (label: string, what: Typed, ok: boolean) => ({ label, disabled: !ok, run: () => void this.typeAtClick(i, what) })
    return [one('Type password where I click', 'password', !!d.password), one('Type username where I click', 'username', !!d.username), one('Type username, Tab, password', 'login', !!d.password && !!d.username), one('Type one-time code', 'totp', !!d.totp)]
  }
  canType = (i: Item) => this.real && i.type === 'login' && !i.deleted && (!i.reprompt || !!i.opened)
  /** Puts what the others know into one login, and the others in the trash. Returns why it failed, if it did. */
  async merge(acc: string, keep: string, others: string[]): Promise<string | null> {
    if (this.blocked([acc])) return 'Wait until the last change is saved.'
    const x = await this.act(acc, () => live.dupesMerge(acc, keep, others), true)
    return typeof x === 'string' ? x : null
  }
  savePrefs() { if (native) void live.stayInTray(this.prefs.tray); localStorage.setItem(PREFS, JSON.stringify($state.snapshot(this.prefs))) }

  // ---------- lookups
  acc = (id: string) => this.accounts.find((a) => a.id === id)!
  org = (id: string) => this.orgs.find((o) => o.id === id)!
  placeById = $derived(new Map(this.places.map((p) => [p.id, p])))
  itemById = $derived(new Map(this.items.map((i) => [i.id, i])))
  unlocked = $derived(this.accounts.filter((a) => !a.locked))
  lockedAccounts = $derived(this.accounts.filter((a) => a.locked))
  accOf = (kind: 'folder' | 'col', owner: string) => (kind === 'folder' ? this.acc(owner) : this.acc(this.org(owner).acc))
  current = $derived(this.active ? this.itemById.get(this.active) ?? null : null)

  /** Items in unlocked vaults only. A locked vault contributes nothing anywhere. */
  readable = $derived.by(() => { const ok = new Set(this.unlocked.map((a) => a.id)); return this.items.filter((i) => ok.has(i.acc)) })
  live = $derived(this.readable.filter((i) => !i.deleted && !i.archived))

  wherePaths(i: Item): string[] {
    const out: string[] = []
    const f = i.folder && this.placeById.get(i.folder)
    if (f) out.push(f.path)
    for (const c of i.cols) { const p = this.placeById.get(c); if (p) out.push(`${this.org(p.owner).name}/${p.path}`) }
    return out
  }
  /** What agents can use now, and how each asks. Comes from what is shared, so it is never out of date on an item. */
  agentAsk = $derived(new Map((this.agents?.on ? this.agents.items : []).filter((x) => x.usable).map((x) => [`${x.acc}:${x.item}`, x.ask])))
  docs = $derived.by(() => {
    const m = new Map<string, Doc>()
    for (const i of this.readable) m.set(i.id, {
      id: i.id, type: i.type, name: i.name, user: i.data.username ?? i.data.holder ?? i.data.fullName ?? '',
      urls: i.uris.join(' '), paths: this.wherePaths(i), vault: this.acc(i.acc).name,
      other: [i.notes, i.data.email, ...i.fields.flatMap((f) => (f.hidden ? [f.name] : [f.name, f.value]))].filter(Boolean).join(' '),
      totp: !!i.data.totp, fav: i.fav, shared: !!i.org, agent: this.agentAsk.get(i.id),
    })
    return m
  })

  /** Items directly in, and in or below, every place. */
  counts = $derived.by(() => {
    const m = new Map<string, number>()
    const add = (k: string) => m.set(k, (m.get(k) ?? 0) + 1)
    for (const i of this.live) {
      add('v:' + i.acc)
      if (i.fav) add('fav')
      if (i.org) add('org:' + i.org)
      if (!i.folder && !i.org) add('nofolder:' + i.acc)
      const seen = new Set<string>()
      for (const id of [i.folder, ...i.cols]) {
        const p = id && this.placeById.get(id)
        if (p) for (let q = p.path; q; q = parent(q)) seen.add(`${p.kind}:${p.owner}:${q}`)
      }
      seen.forEach(add)
    }
    m.set('all', this.live.length)
    m.set('archive', this.readable.filter((i) => i.archived && !i.deleted).length)
    m.set('trash', this.readable.filter((i) => i.deleted).length)
    return m
  })
  tree = (kind: 'folder' | 'col', owner: string): Node[] => buildTree(this.places.filter((p) => p.kind === kind && p.owner === owner))

  // ---------- scope and results
  inScope(i: Item, sc: Scope, deep = true): boolean {
    if (sc.kind === 'trash') return !!i.deleted
    if (i.deleted) return false
    if (sc.kind === 'archive') return !!i.archived
    if (i.archived) return false
    switch (sc.kind) {
      case 'all': return true
      case 'fav': return i.fav
      case 'vault': return i.acc === sc.acc
      case 'nofolder': return i.acc === sc.acc && !i.folder && !i.org
      case 'org': return i.org === sc.org
      case 'place': return [i.folder, ...i.cols].some((id) => {
        const p = id && this.placeById.get(id)
        return !!p && p.kind === sc.place && p.owner === sc.owner && (deep ? within(p.path, sc.path) : p.path === sc.path)
      })
    }
  }
  scopeAcc(sc: Scope): Account | null {
    if (sc.kind === 'vault' || sc.kind === 'nofolder') return this.acc(sc.acc)
    if (sc.kind === 'org') return this.acc(this.org(sc.org).acc)
    if (sc.kind === 'place') return this.accOf(sc.place, sc.owner)
    return null
  }
  scopeName(sc: Scope): string {
    switch (sc.kind) {
      case 'all': return 'All vaults'
      case 'fav': return 'Favorites'
      case 'trash': return 'Trash'
      case 'archive': return 'Archive'
      case 'vault': return this.acc(sc.acc).name
      case 'nofolder': return 'No folder'
      case 'org': return this.org(sc.org).name
      case 'place': return leaf(sc.path)
    }
  }
  /** The route from "All vaults" down to a scope. */
  route(sc: Scope): Stop[] {
    const out: Stop[] = [{ scope: { kind: 'all' }, label: 'All vaults' }]
    const push = (x: Scope) => out.push({ scope: x, label: this.scopeName(x) })
    const a = this.scopeAcc(sc)
    if (a) push({ kind: 'vault', acc: a.id })
    if (sc.kind === 'org') push(sc)
    if (sc.kind === 'place') {
      if (sc.place === 'col') push({ kind: 'org', org: sc.owner })
      const parts = sc.path.split('/')
      parts.forEach((_, n) => push({ ...sc, path: parts.slice(0, n + 1).join('/') }))
    }
    if (sc.kind === 'fav' || sc.kind === 'trash' || sc.kind === 'archive' || sc.kind === 'nofolder') push(sc)
    return out
  }
  stops = $derived(this.route(this.scope))
  parsed = $derived(parseQuery(this.query))
  searching = $derived(!this.parsed.empty || !!this.type)
  hits = $derived.by(() => {
    const m = new Map<string, number>()
    for (const i of this.readable) {
      if (this.type && i.type !== this.type) continue
      const n = this.parsed.empty ? 1 : score(this.docs.get(i.id)!, this.parsed)
      if (n) m.set(i.id, n)
    }
    return m
  })
  countIn = (sc: Scope) => { let n = 0; const deep = scopeKey(sc) === scopeKey(this.scope) ? this.deep : true; for (const id of this.hits.keys()) if (this.inScope(this.itemById.get(id)!, sc, deep)) n++; return n }
  /** Where an item sits, relative to the current place. */
  where(i: Item): string {
    const paths = this.wherePaths(i)
    if (this.scope.kind === 'place') {
      const root = this.scope.place === 'col' ? `${this.org(this.scope.owner).name}/${this.scope.path}` : this.scope.path
      const p = paths.find((x) => within(x, root))
      if (p) return p.slice(root.length + 1) || (this.scope.place === 'col' ? 'This collection' : 'This folder')
    }
    return paths.join(', ') || (i.org ? this.org(i.org).name : 'No folder')
  }
  results = $derived.by(() => {
    const list = this.readable.filter((i) => this.hits.has(i.id) && this.inScope(i, this.scope, this.deep))
    const { key, dir } = this.sort
    const cmp = (a: string, b: string) => a.localeCompare(b, undefined, { numeric: true, sensitivity: 'base' })
    const by = (a: Item, b: Item) =>
      key === 'changed' ? b.changed - a.changed
      : key === 'user' ? cmp(this.docs.get(a.id)!.user || '\uffff', this.docs.get(b.id)!.user || '\uffff')
      : key === 'where' ? cmp(this.where(a), this.where(b)) : cmp(a.name, b.name)
    return list.sort((a, b) => (this.ranked && this.hits.get(b.id)! - this.hits.get(a.id)!) || by(a, b) * dir || cmp(a.name, b.name))
  })

  // ---------- navigation and selection
  guard(next: () => void) {
    if (this.draft && JSON.stringify($state.snapshot(this.draft.item)) !== this.draft.orig) this.dialog = { kind: 'discard', next: () => { this.draft = null; next() } }
    else { this.draft = null; next() }
  }
  go(sc: Scope, keepQuery = false) {
    this.guard(() => {
      this.scope = sc; this.resume = null
      if (!keepQuery) { this.query = ''; this.type = ''; this.best = true }
      this.reveal(sc)
      this.sel = []; this.narrowNav = false
      if (this.active && !this.results.some((i) => i.id === this.active)) this.active = null
    })
  }
  reveal(sc: Scope) {
    const a = this.scopeAcc(sc)
    if (a) this.open['v:' + a.id] = true
    if (sc.kind === 'place') {
      if (sc.place === 'col') this.open['org:' + sc.owner] = true
      for (let p = parent(sc.path); p; p = parent(p)) this.open[`${sc.place}:${sc.owner}:${p}`] = true
    }
  }
  widen() { const n = this.stops.length; if (n > 1) this.go(this.stops[n - 2].scope, true) }
  pick(id: string, how: 'one' | 'toggle' | 'range' = 'one') {
    this.guard(() => {
      if (how === 'toggle') {
        const base = this.sel.length ? this.sel : this.active ? [this.active] : []
        this.sel = base.includes(id) ? base.filter((x) => x !== id) : [...base, id]
        this.anchor = id
        if (this.sel.length === 1) { this.active = this.sel[0]; this.sel = [] }
      } else if (how === 'range') {
        const ids = this.results.map((i) => i.id)
        const a = Math.max(0, ids.indexOf(this.anchor ?? this.active ?? id)), b = ids.indexOf(id)
        this.sel = ids.slice(Math.min(a, b), Math.max(a, b) + 1)
      } else { this.active = id; this.sel = []; this.anchor = id }
    })
  }
  /** Checkboxes build a selection without touching the open item. */
  check(id: string, range = false) {
    this.guard(() => {
      if (range && this.anchor) {
        const ids = this.results.map((i) => i.id), a = Math.max(0, ids.indexOf(this.anchor)), b = ids.indexOf(id)
        this.sel = [...new Set([...this.sel, ...ids.slice(Math.min(a, b), Math.max(a, b) + 1)])]
      } else this.sel = this.sel.includes(id) ? this.sel.filter((x) => x !== id) : [...this.sel, id]
      this.anchor = id
    })
  }
  allChecked = $derived(this.sel.length > 0 && this.sel.length >= this.results.length)
  checkAll() { this.guard(() => (this.sel = this.allChecked ? [] : this.results.map((i) => i.id))) }
  askMove(ids = this.chosen) { if (ids.length && !this.itemById.get(ids[0])?.deleted && !this.blocked(this.accsOf(ids))) this.dialog = { kind: 'move', ids, dest: null } }
  step(d: number) {
    const ids = this.results.map((i) => i.id)
    if (!ids.length) return
    const n = this.active ? ids.indexOf(this.active) : -1
    this.pick(ids[Math.min(ids.length - 1, Math.max(0, n < 0 ? (d > 0 ? 0 : ids.length - 1) : n + d))])
  }
  chosen = $derived(this.sel.length ? this.sel : this.active ? [this.active] : [])
  /** Opens an item in the place where it is filed. */
  showItem(i: Item) {
    const p = this.placeById.get(i.folder ?? i.cols[0] ?? '')
    this.guard(() => {
      this.go(i.deleted ? { kind: 'trash' } : i.archived ? { kind: 'archive' } : p ? { kind: 'place', place: p.kind, owner: p.owner, path: p.path } : { kind: 'vault', acc: i.acc })
      this.active = i.id; this.anchor = i.id
    })
  }

  // ---------- messages, undo, clipboard
  say(text: string, o: { undo?: boolean; until?: number } = {}) {
    clearTimeout(this.toastTimer)
    this.toast = { id: Math.random(), text, ...o }
    this.toastTimer = window.setTimeout(() => (this.toast = null), o.undo ? 9000 : 4000)
  }
  /** Makes a change here at once. Real vaults then save it, and put it back if that fails. */
  commit(text: string, fn: () => void, undo = true) {
    if (this.real) { const was = snap(this.places, this.items); fn(); void this.save(text, was, !undo); return }
    this.undoStack.push({ text, places: $state.snapshot(this.places), items: $state.snapshot(this.items) as Item[], open: $state.snapshot(this.open), scope: $state.snapshot(this.scope) as Scope })
    if (this.undoStack.length > 30) this.undoStack.shift()
    fn()
    this.say(text, { undo: true })
  }
  private isOpen = (acc: string) => this.accounts.some((a) => a.id === acc && !a.locked)
  private remember(text: string, patches: Patch[]) { this.saved.push({ text, patches }); if (this.saved.length > 30) this.saved.shift() }
  /** Runs a change that can only be shown once the server has made it. Returns null if it failed, after saying why. */
  private async act<T extends { vault: Vault; error: string | null }>(acc: string, run: () => Promise<T>, quiet = false): Promise<T | string> {
    this.saving = true; this.syncing = [...this.syncing, acc]
    let out: T | string
    try { const x = await run(); if (this.isOpen(acc)) this.fill(acc, x.vault); out = x.error ?? x } catch (e) { out = String(e); if (this.isOpen(acc)) this.selfLocked(acc, e) }
    const n = this.syncing.indexOf(acc); this.syncing = this.syncing.filter((_, i) => i !== n); this.saving = false
    if (typeof out === 'string' && !quiet) this.say(`Not saved: ${out}`)
    return out
  }
  /** Applies one side of a patch to what is on screen. */
  private patch(p: Patch) {
    const gone = new Set(p.places.filter((x) => !x.after).map((x) => x.id))
    this.places = this.places.filter((x) => !gone.has(x.id))
    for (const x of p.places) { const at = this.places.find((y) => y.id === x.id); if (at && x.after) at.path = x.after.path; else if (x.after) this.places.push({ ...x.after }) }
    const by = new Map(p.items.map((x) => [x.id, x.after]))
    for (const i of this.items) { const t = by.get(i.id); if (t) Object.assign(i, t, { cols: [...t.cols] }) }
  }
  private async save(text: string, was: Snap, final = false, undoing = false) {
    const patches = compare(was, snap(this.places, this.items), (p) => this.accOf(p.kind, p.owner).id)
    if (!patches.length) return
    this.saving = true
    const bad: string[] = [], done: Patch[] = []
    for (const p of patches) {
      this.syncing = [...this.syncing, p.acc]
      const open = () => this.accounts.some((a) => a.id === p.acc && !a.locked)
      try {
        const r = await live.change(p.acc, toOps(p))
        if (open()) this.fill(p.acc, r.vault)
        this.saved = this.saved.map((u) => ({ ...u, patches: u.patches.map((x) => (x.acc === p.acc ? relabel(x, r.made) : x)) }))
        if (r.error) bad.push(r.error); else done.push(relabel(p, r.made))
      } catch (e) { if (open()) { this.patch(invert(p)); bad.push(String(e)); this.selfLocked(p.acc, e) } }
      const n = this.syncing.indexOf(p.acc); this.syncing = this.syncing.filter((_, i) => i !== n)
    }
    this.saving = false
    const kept = done.filter((p) => this.accounts.some((a) => a.id === p.acc && !a.locked))
    if (kept.length && !undoing && !final) this.remember(text, kept)
    if (this.scope.kind === 'place' && !this.placeExists(this.scope)) this.go(this.scope.place === 'col' ? { kind: 'org', org: this.scope.owner } : { kind: 'vault', acc: this.scope.owner })
    if (bad.length) this.say(`${undoing ? 'Not everything was undone' : 'Not saved'}: ${bad.join(' ')}`)
    else if (kept.length) this.say(text, { undo: !undoing && !final })
  }
  private selfLocked(id: string, e: unknown) { if (String(e).includes('locked itself')) this.lock(id) }
  undo() {
    if (this.real) {
      const u = this.saved.at(-1)
      if (!u) return this.say('Nothing to undo')
      if (this.blocked(u.patches.map((p) => p.acc))) return
      this.saved.pop()
      const was = snap(this.places, this.items)
      for (const p of u.patches) this.patch(invert(p))
      this.sel = []
      return void this.save(`Undone: ${u.text}`, was, true, true)
    }
    const u = this.undoStack.pop()
    if (!u) return this.say('Nothing to undo')
    this.places = u.places; this.items = u.items; this.draft = null
    this.open = { ...u.open, ...this.open }
    if (this.active && !this.itemById.has(this.active)) this.active = null
    this.sel = this.sel.filter((id) => this.itemById.has(id))
    if (this.scope.kind === 'place' && !this.placeExists(this.scope)) this.go(u.scope)
    this.say(`Undone: ${u.text}`)
  }
  placeExists = (sc: Extract<Scope, { kind: 'place' }>) => this.places.some((p) => p.kind === sc.place && p.owner === sc.owner && within(p.path, sc.path))
  async copy(value: string, label: string, name = '') {
    const native = '__TAURI_INTERNALS__' in window
    const wait = this.prefs.clearAfter
    if (!value) return this.say(`${name || 'This item'} has no ${label.toLowerCase()}`)
    try {
      if (native) await (await import('@tauri-apps/api/core')).invoke('copy_secret', { text: value, clearAfter: wait })
      else await navigator.clipboard.writeText(value)
    } catch { return this.say('Copy failed. Click inside the window and try again.') }
    const what = name ? `${name}: ${label.toLowerCase()} copied` : `${label} copied`
    // Only the native shell can clear reliably, so only it says so.
    this.say(native && wait ? `${what}. Clears in ${wait} s.` : what)
  }
  /** Opens a website in the person's browser: the one given, or the item's first that can be opened. */
  async visit(i: Item | null | undefined, saved?: string) {
    if (!i) return
    const url = saved === undefined ? i.uris.map(webUrl).find(Boolean) : webUrl(saved)
    if (!url) return this.say(`${i.name || 'This item'} has no website to open`)
    if (!native) return void window.open(url, '_blank', 'noopener')
    try { await live.openWebsite(url) } catch (e) { this.say(String(e)) }
  }
  /** Copies a value that Rust is holding. It never reaches this window. */
  async copyHeld(i: Item, key: string, label: string) {
    const wait = this.prefs.clearAfter
    try { await live.copyHeld(i, key, wait) } catch (e) { return this.say(String(e)) }
    this.say(`${i.name}: ${label.toLowerCase()} copied.${wait ? ` Clears in ${wait} s.` : ''}`)
  }
  async copyField(i: Item | null | undefined, key: 'username' | 'password' | 'totp') {
    if (!i) return this.say('Select an item first')
    const label = { username: 'Username', password: 'Password', totp: 'Code' }[key]
    let v = i.data[key] ?? ''
    if (v === HELD) return this.copyHeld(i, key, label)
    if (key === 'totp' && v) try { v = await totp(v) } catch { return this.say('The authenticator key on this item is not valid') }
    await this.copy(v, label, i.name)
  }

  // ---------- items
  /** Whether an item can be moved to the trash. Editing needs its contents to be complete as well. */
  canChange = (i: Item) => this.canWrite(i.acc) && i.edit !== false && (!i.org || i.cols.length === 0 || i.cols.some((c) => !this.placeById.get(c)?.readOnly))
  canEdit = (i: Item) => this.canChange(i) && !i.fixed
  newItem(type: ItemType = 'login') {
    const sc = this.scope
    const a = this.scopeAcc(sc) ?? this.unlocked.find((x) => this.canWrite(x.id)) ?? this.unlocked[0]
    if (!a || a.locked) return this.say('Unlock a vault first')
    if (this.blocked([a.id])) return
    const p = sc.kind === 'place' ? this.places.find((x) => x.kind === sc.place && x.owner === sc.owner && x.path === sc.path) : undefined
    const col = p?.kind === 'col' && !p.readOnly ? p : undefined
    const item: Item = { id: crypto.randomUUID(), acc: a.id, type, name: '', data: {}, uris: type === 'login' ? [''] : [], notes: '', fields: [], folder: p?.kind === 'folder' ? p.id : null, org: col ? col.owner : null, cols: col ? [col.id] : [], fav: false, created: Date.now(), changed: Date.now(), history: [], deleted: null }
    this.guard(() => { this.sel = []; this.draft = { item, isNew: true, orig: JSON.stringify(item) } })
  }
  editItem(i: Item) {
    if (this.blocked([i.acc])) return
    if (i.deleted) return this.say('Restore this item before editing it')
    if (i.fixed) return this.say(i.fixed)
    if (!this.canEdit(i)) return this.say('You can view this shared item but not change it')
    const item = $state.snapshot(i) as Item
    this.sel = []; this.active = i.id
    this.draft = { item, isNew: false, orig: JSON.stringify(item) }
  }
  async saveDraft() {
    const d = this.draft
    if (!d || this.blocked([d.item.acc])) return
    const next = derive($state.snapshot(d.item) as Item)
    next.name = next.name.trim(); next.uris = next.uris.map((u) => u.trim()).filter(Boolean)
    next.fields = next.fields.filter((f) => f.name.trim() || f.value)
    if (this.real) {
      d.error = ''
      const x = await this.act(next.acc, () => live.saveItem(next, d.isNew), true)
      const id = typeof x === 'string' ? null : d.isNew ? x.made.get(`${next.acc}:new`) : next.id, i = id && this.itemById.get(id)
      // The draft stays open after a failure, so nothing typed is lost.
      if (typeof x === 'string') { if (this.draft === d) d.error = /out of date|changed somewhere else/.test(x) ? 'this item changed somewhere else. Cancel, sync, then open it again.' : x; else this.say(`Not saved: ${x}`); return }
      if (i && d.isNew) this.remember(`${i.name} added`, [{ acc: i.acc, places: [], items: [{ id: i.id, org: i.org, before: { folder: i.folder, cols: [...i.cols], fav: i.fav, deleted: 1 }, after: { folder: i.folder, cols: [...i.cols], fav: i.fav, deleted: null } }] }])
      if (this.draft === d) { this.draft = null; if (i) { if (!this.results.some((y) => y.id === i.id)) this.showItem(i); this.active = i.id } }
      this.say(d.isNew ? `${next.name} added` : `${next.name} saved`, { undo: d.isNew })
      return
    }
    next.changed = Date.now()
    this.commit(d.isNew ? `${next.name} added` : `${next.name} saved`, () => {
      if (d.isNew) this.items.push(next)
      else {
        const n = this.items.findIndex((x) => x.id === next.id), old = this.items[n]
        if (old.data.password && old.data.password !== next.data.password) next.history = [{ value: old.data.password, until: Date.now() }, ...next.history].slice(0, 5)
        this.items[n] = next
      }
    })
    this.draft = null
    if (!this.results.some((x) => x.id === next.id)) this.showItem(this.itemById.get(next.id)!)
    this.active = next.id
  }
  /** Opens an item that asks for the master password again. Returns why it failed, if it did. */
  async openItem(i: Item, password: string): Promise<string | null> {
    this.closeItem()
    try {
      const x = await live.openItem(i, password), n = this.items.findIndex((y) => y.id === i.id)
      if (n < 0 || this.active !== i.id) { void live.closeItem(i.acc); return null }
      this.shut = $state.snapshot(this.items[n]) as Item
      this.items[n] = x
      return null
    } catch (e) { this.selfLocked(i.acc, e); return String(e) }
  }
  closeItem() {
    const x = this.shut
    if (!x) return
    this.shut = null
    void live.closeItem(x.acc)
    const n = this.items.findIndex((y) => y.id === x.id)
    if (n >= 0) this.items[n] = x
  }
  /** Follows the selected item, so an opened one closes when the person moves on. */
  moved(active: string | null) { if (this.shut && this.shut.id !== active) this.closeItem() }

  /** Saves a key as a new login. Returns the item, or why it failed. */
  async keepKey(acc: string | undefined, name: string, key: string): Promise<Item | string> {
    if (!acc) return 'Unlock a vault that opens with rbw first.'
    if (this.saving) return 'Still saving the last change. Try again in a moment.'
    const item: Item = { id: 'new', acc, type: 'login', name, data: { password: key }, uris: [], notes: '', fields: [], folder: null, org: null, cols: [], fav: false, created: 0, changed: 0, history: [], deleted: null }
    const x = await this.act(acc, () => live.saveItem(item, true), true)
    return typeof x === 'string' ? x : this.itemById.get(x.made.get(`${acc}:new`) ?? '') ?? 'The key was saved, but could not be found again. Choose it above.'
  }

  // ---------- attached files
  async saveFile(i: Item, file: string) {
    this.say('Fetching the file…', { until: 1 })
    try { const n = await live.fileSave(i, file); if (n) this.say(`${n} saved`); else this.toast = null } catch (e) { this.say(String(e)); this.selfLocked(i.acc, e) }
  }
  async addFile(i: Item) {
    if (this.blocked([i.acc])) return
    let none = false
    const x = await this.act(i.acc, async () => { const r = await live.fileAdd(i); if (!r) { none = true; throw 'none' } return r }, true)
    if (none) return
    this.say(typeof x === 'string' ? `Not added: ${x}` : `${x.name} added`)
  }
  async removePasskey(i: Item, key: string, site: string) {
    if (this.blocked([i.acc])) return
    if (typeof (await this.act(i.acc, () => live.passkeyDrop(i, key))) !== 'string') this.say(`Passkey for ${site} deleted from ${i.name}`)
  }
  async removeFile(i: Item, file: string, name: string) {
    if (this.blocked([i.acc])) return
    if (typeof (await this.act(i.acc, () => live.fileRemove(i, file))) !== 'string') this.say(`${name} deleted`)
  }

  // ---------- Sends
  /** Returns why it failed, if it did. A new one's link is copied at once. */
  async saveSend(acc: string, old: Send | null, d: SendDraft, withFile: boolean): Promise<string | null> {
    const x = await this.act(acc, () => live.sendSave(acc, old, d, withFile), true)
    if (typeof x === 'string') return x
    if (!old && x.id) await this.copySend(acc, x.id, `${d.name} created. Link copied.`); else this.say(`${d.name} saved`)
    return null
  }
  async copySend(acc: string, id: string, text = 'Link copied') { try { await live.sendCopy(acc, id); this.say(text) } catch (e) { this.say(String(e)) } }
  async removeSend(x: Send) { if (!this.blocked([x.acc]) && typeof (await this.act(x.acc, () => live.change(x.acc, [{ op: 'removeSends', ids: [x.id] }]))) !== 'string') this.say(`${x.name} deleted. Its link no longer works.`) }

  /** Returns why it failed, if it did. */
  async runImport(acc: string, doubles: boolean): Promise<string | null> {
    const x = await this.act(acc, () => live.importRun(acc, doubles), true)
    if (typeof x === 'string') return x
    this.say(x.added === x.wanted ? `${s(x.added, 'item')} imported to ${this.acc(acc).name}` : `Bitwarden kept ${x.added} of ${s(x.wanted, 'item')}. Check ${this.acc(acc).name} before you delete the file.`)
    return null
  }
  private each(ids: string[], fn: (i: Item) => void) { const set = new Set(ids); for (const i of this.items) if (set.has(i.id)) fn(i) }
  private label = (ids: string[]) => (ids.length === 1 ? this.itemById.get(ids[0])!.name : s(ids.length, 'item'))
  favorite(ids: string[]) {
    if (this.blocked(this.accsOf(ids))) return
    const on = !ids.every((id) => this.itemById.get(id)?.fav)
    this.commit(`${this.label(ids)} ${on ? 'added to' : 'removed from'} favorites`, () => this.each(ids, (i) => (i.fav = on)))
  }
  /** Archived items stay in the vault but out of every list and search except their own. */
  archive(ids: string[], on: boolean) {
    if (this.blocked(this.accsOf(ids))) return
    const at = this.results.findIndex((i) => i.id === ids[0])
    this.guard(() => {
      this.commit(`${this.label(ids)} ${on ? 'archived' : 'moved out of the archive'}`, () => this.each(ids, (i) => (i.archived = on)))
      this.sel = []
      this.active = this.results[Math.min(at, this.results.length - 1)]?.id ?? null
    })
  }
  trash(ids: string[]) {
    if (this.blocked(this.accsOf(ids))) return
    const ok = ids.filter((id) => this.canChange(this.itemById.get(id)!))
    if (!ok.length) return this.say('You can view these shared items but not delete them')
    const at = this.results.findIndex((i) => i.id === ok[0])
    this.guard(() => {
      this.commit(`${this.label(ok)} moved to trash${ok.length < ids.length ? `. ${ids.length - ok.length} view-only skipped` : ''}`, () => this.each(ok, (i) => (i.deleted = Date.now())))
      this.sel = []
      this.active = this.results[Math.min(at, this.results.length - 1)]?.id ?? null
    })
  }
  restore(ids: string[]) { if (this.blocked(this.accsOf(ids))) return; this.commit(`${this.label(ids)} restored`, () => this.each(ids, (i) => (i.deleted = null))); this.sel = []; this.active = null }
  purge(ids: string[]) {
    if (this.blocked(this.accsOf(ids))) return
    const text = `${this.label(ids)} deleted`
    this.sel = []; this.active = null
    if (this.real) return void this.purgeReal(ids, text)
    const set = new Set(ids); this.commit(text, () => (this.items = this.items.filter((i) => !set.has(i.id))))
  }
  private async purgeReal(ids: string[], text: string) {
    for (const acc of this.accsOf(ids)) {
      const mine = ids.filter((id) => this.itemById.get(id)?.acc === acc).map((id) => id.slice(acc.length + 1))
      if (typeof (await this.act(acc, () => live.change(acc, [{ op: 'purge', ids: mine }]))) === 'string') return
    }
    this.say(text)
  }

  // ---------- moving items
  destName = (d: Dest) => (d.kind === 'nofolder' ? 'No folder' : d.path)
  destAcc = (d: Dest) => (d.kind === 'col' ? this.org(d.owner).acc : d.owner)
  /** What a move would do: filing stays inside a vault, sharing changes the owner, another vault gets a copy. */
  effect(ids: string[], d: Dest) {
    const out = { file: [] as string[], share: [] as string[], copy: [] as string[] }
    for (const id of ids) {
      const i = this.itemById.get(id)!
      if (i.acc !== this.destAcc(d) || (d.kind === 'col' && i.org && i.org !== d.owner)) out.copy.push(id)
      else if (d.kind === 'col' && !i.org) out.share.push(id)
      else out.file.push(id)
    }
    return out
  }
  /** Real vaults put the account in front of every id. */
  private newId = (acc: string) => (this.real ? `${acc}:${crypto.randomUUID()}` : crypto.randomUUID())
  /** Why this move can't be done, if it can't. */
  cannot(ids: string[], d: Dest, keep = false): string | null {
    const e = this.effect(ids, d), to = this.destAcc(d), items = (l: string[]) => l.map((id) => this.itemById.get(id)!)
    if (!this.canWrite(to)) return `${this.acc(to).name} is read-only through bw.`
    const stuck = items(e.copy).find((i) => i.fixed)
    if (stuck) return `${stuck.name} can't be copied to another vault from here.`
    if (keep) return null
    const files = items(e.copy).find((i) => i.files)
    if (files) return `${files.name} has attached files, which can't be copied. Keep the original to copy the rest.`
    const seen = items(e.copy).find((i) => !this.canChange(i))
    if (seen) return `You can only view ${seen.name}, so it can't be moved. Keep the original to copy it.`
    return null
  }
  private place(d: Dest) { return this.places.find((p) => p.kind === d.kind && p.owner === d.owner && p.path === d.path) }
  private ensurePlace(d: Dest): string | null {
    if (d.kind === 'nofolder') return null
    const hit = this.place(d)
    if (hit) return hit.id
    const p: Place = { id: this.newId(this.destAcc(d)), kind: d.kind, owner: d.owner, path: d.path, manage: true, like: this.nearest(d.kind, d.owner, d.path) }
    this.places.push(p)
    return p.id
  }
  /** The closest existing collection above a path. A new collection inside it opens to the same people. */
  private nearest(kind: string, owner: string, path: string) { for (let p = parent(path); kind === 'col' && p; p = parent(p)) { const hit = this.places.find((x) => x.kind === 'col' && x.owner === owner && x.path === p); if (hit) return hit.id } return null }
  requestMove(ids: string[], d: Dest) {
    if (this.blocked(this.accsOf(ids))) return
    if (!this.canFile(d)) return this.say(`You can only view ${leaf(d.path)}`)
    const e = this.effect(ids, d)
    if (e.share.length || e.copy.length) this.dialog = { kind: 'move', ids, dest: d }
    else this.move(ids, d)
  }
  move(ids: string[], d: Dest, keep = false) {
    if (this.blocked([...this.accsOf(ids), this.destAcc(d)]) || this.cannot(ids, d, keep)) return
    const e = this.effect(ids, d)
    if (this.real && (e.share.length || e.copy.length)) return void this.moveReal(ids, d, keep)
    const verb = keep && e.copy.length === ids.length ? 'copied' : e.share.length === ids.length ? 'shared' : 'moved'
    this.commit(`${this.label(ids)} ${verb} to ${d.kind === 'nofolder' ? 'No folder' : leaf(d.path)}`, () => {
      const id = this.ensurePlace(d)
      const org = d.kind === 'col' ? d.owner : null
      this.each([...e.file, ...e.share], (i) => {
        if (org) i.org = org
        Object.assign(i, this.filed(i, d, id))
      })
      for (const c of e.copy) {
        const src = $state.snapshot(this.itemById.get(c)!) as Item
        this.items.push({ ...src, id: crypto.randomUUID(), acc: this.destAcc(d), org, cols: org ? [id!] : [], folder: org ? null : id, changed: Date.now(), created: Date.now() })
        if (!keep) this.itemById.get(c)!.deleted = Date.now()
      }
    })
    this.sel = []
    if (this.active && !this.results.some((i) => i.id === this.active)) this.active = null
  }

  /** Where an item sits after being filed somewhere in its own vault. */
  private filed(i: { folder: string | null; cols: string[] }, d: Dest, id: string | null) {
    if (d.kind !== 'col') return { folder: id, cols: i.cols }
    // Moving between collections replaces the one being viewed and leaves any others alone.
    const from = this.scope
    const here = from.kind === 'place' && from.place === 'col' ? i.cols.filter((c) => { const p = this.placeById.get(c); return p?.owner === from.owner && within(p.path, from.path) }) : i.cols
    return { folder: i.folder, cols: [...new Set([...i.cols.filter((c) => !here.includes(c)), id!])] }
  }
  /** Sharing, and moving between vaults. Each step is finished by the server before the next one starts. */
  private async moveReal(ids: string[], d: Dest, keep: boolean) {
    const e = this.effect(ids, d), to = this.destAcc(d), org = d.kind === 'col' ? d.owner : null, name = d.kind === 'nofolder' ? `${this.acc(to).name}` : leaf(d.path)
    const raw = (acc: string, x: string) => x.slice(acc.length + 1), patches: Patch[] = [], from = this.accsOf(e.copy).map((acc) => [acc, e.copy.filter((id) => this.itemById.get(id)!.acc === acc)] as const)
    const text = `${this.label(ids)} ${e.share.length === ids.length ? 'shared' : e.copy.length === ids.length && keep ? 'copied' : 'moved'} to ${name}`
    const spots = new Map(ids.map((id) => { const i = this.itemById.get(id)!; return [id, { org: i.org, folder: i.folder, cols: [...i.cols], fav: i.fav }] }))
    this.sel = []
    const stop = (why = '') => { if (patches.length) this.remember(text, patches); if (why) this.say(why) }
    let place = this.place(d)?.id ?? null
    if (!place && d.kind !== 'nofolder') {
      const ref = this.newId(to), after: Place = { id: ref, kind: d.kind, owner: d.owner, path: d.path, like: this.nearest(d.kind, d.owner, d.path) }
      const x = await this.act(to, () => live.change(to, toOps({ acc: to, places: [{ id: ref, before: null, after }], items: [] })))
      if (typeof x === 'string') return
      place = x.made.get(ref)!
      patches.push({ acc: to, places: [{ id: place, before: null, after: { ...after, id: place } }], items: [] })
    }
    const ops: Op[] = toOps({ acc: to, places: [], items: e.file.map((id) => { const { org, ...x } = spots.get(id)!, before = { ...x, deleted: null }; return { id, org, before, after: { ...before, ...this.filed(before, d, place) } } }) })
    if (e.share.length) ops.push({ op: 'share', ids: e.share.map((x) => raw(to, x)), org: raw(to, org!), cols: [raw(to, place!)] })
    if (ops.length && typeof (await this.act(to, () => live.change(to, ops))) === 'string') return stop()
    for (const [acc, list] of from) {
      if (!this.isOpen(acc) || !this.isOpen(to)) return stop('A vault was locked before everything had moved. The rest stayed where it was.')
      const x = await this.act(to, async () => { const y = await live.transfer(acc, list, to, { folder: org ? null : place, org, cols: org ? [place!] : [] }, keep); if (y.from && this.isOpen(acc)) this.fill(acc, y.from); note(y); return { vault: y.to, error: y.error } })
      if (typeof x === 'string') return stop()
      function note(y: Awaited<ReturnType<typeof live.transfer>>) {
        if (!y.made.size) return
        const at = { folder: org ? null : place, cols: org ? [place!] : [] }
        patches.push({ acc: to, places: [], items: [...y.made].map(([old, id]) => ({ id, org, before: { ...at, fav: spots.get(old)!.fav, deleted: 1 }, after: { ...at, fav: spots.get(old)!.fav, deleted: null } })) })
        if (y.trashed) patches.push({ acc, places: [], items: [...y.made.keys()].map((old) => { const { org, ...p } = spots.get(old)!; return { id: old, org, before: { ...p, deleted: null }, after: { ...p, deleted: 1 } } }) })
      }
    }
    if (this.active && !this.results.some((i) => i.id === this.active)) this.active = null
    // Sharing can't be taken back, so a mixed move is not offered as something to undo.
    if (e.share.length || e.file.length) return this.say(text)
    stop(); this.say(text, { undo: true })
  }

  // ---------- folders and collections
  /** Every path in a tree, including parents that exist only as part of a longer name. */
  paths(kind: 'folder' | 'col', owner: string) {
    const out: { path: string; readOnly: boolean }[] = []
    const walk = (ns: Node[]) => ns.forEach((n) => { if (n.id || this.canShape(kind, owner)) out.push({ path: n.path, readOnly: n.readOnly }); walk(n.children) })
    walk(this.tree(kind, owner))
    return out
  }
  canFile = (d: Dest) => { if (d.kind !== 'col') return true; const p = this.places.find((x) => x.kind === 'col' && x.owner === d.owner && x.path === d.path); return p ? !p.readOnly : this.canShape('col', d.owner) }
  /** Whether new folders or collections can be added. */
  canShape = (kind: 'folder' | 'col', owner: string) => { if (kind === 'folder') return this.canWrite(owner); const o = this.org(owner); return this.canWrite(o.acc) && (o.canAdd ?? o.role === 'admin') }
  /** Whether a folder or collection, with everything inside it, can be renamed, moved or deleted. */
  canAlter = (kind: 'folder' | 'col', owner: string, path: string) => kind === 'folder' ? this.canWrite(owner) : this.canWrite(this.org(owner).acc) && this.siblings('col', owner).filter((p) => within(p.path, path)).every((p) => p.manage ?? this.org(owner).role === 'admin')
  /** Items that would be left in no collection, trash included. Only an owner could find those again. */
  stranded(kind: 'folder' | 'col', owner: string, path: string): Item[] {
    if (kind === 'folder' || this.siblings(kind, owner).some((p) => p.path === parent(path) && !p.readOnly)) return []
    const gone = new Set(this.siblings(kind, owner).filter((p) => within(p.path, path)).map((p) => p.id))
    return this.items.filter((i) => i.cols.length > 0 && i.cols.every((c) => gone.has(c)))
  }
  siblings = (kind: 'folder' | 'col', owner: string) => this.places.filter((p) => p.kind === kind && p.owner === owner)
  startNew(place: 'folder' | 'col', owner: string, path = '') {
    if (this.blocked([this.accOf(place, owner).id])) return
    this.open['v:' + this.accOf(place, owner).id] = true
    if (place === 'col') this.open['org:' + owner] = true
    if (path) this.open[`${place}:${owner}:${path}`] = true
    this.edit = { mode: 'new', place, owner, path }
  }
  createPlace(place: 'folder' | 'col', owner: string, path: string): string | null {
    if (this.blocked([this.accOf(place, owner).id])) return null
    if (this.siblings(place, owner).some((p) => p.path.toLowerCase() === path.toLowerCase())) return `${path} already exists. Choose another name.`
    this.commit(`${path} created`, () => this.places.push({ id: this.newId(this.accOf(place, owner).id), kind: place, owner, path, manage: true, like: this.nearest(place, owner, path) }))
    this.go({ kind: 'place', place, owner, path })
    return null
  }
  /** Rename or re-parent. Asks first when more than one stored name changes. Returns an error to show inline. */
  movePlace(place: 'folder' | 'col', owner: string, from: string, to: string, ask = true): string | null {
    if (this.blocked([this.accOf(place, owner).id])) return null
    const plan = planMove(this.siblings(place, owner), from, to)
    if (plan.error) return plan.error
    if (!plan.changes.length) return null
    const same = parent(from) === parent(to)
    const title = same ? `Rename ${leaf(from)} to ${leaf(to)}` : `Move ${leaf(from)} into ${parent(to) || 'the top level'}`
    const apply = () => {
      const next = new Map(plan.changes.map((c) => [c.id, c.to]))
      this.commit(same ? `${leaf(from)} renamed to ${leaf(to)}` : `${leaf(from)} moved to ${parent(to) || 'the top level'}`, () => {
        for (const p of this.places) { const n = next.get(p.id); if (n) p.path = n }
      })
      for (const k of Object.keys(this.open)) {
        const pre = `${place}:${owner}:`
        if (k.startsWith(pre) && within(k.slice(pre.length), from)) { this.open[pre + to + k.slice(pre.length + from.length)] = this.open[k]; delete this.open[k] }
      }
      const sc = this.scope
      if (sc.kind === 'place' && sc.place === place && sc.owner === owner && within(sc.path, from)) this.scope = { ...sc, path: to + sc.path.slice(from.length) }
      this.reveal({ kind: 'place', place, owner, path: to })
    }
    if (ask && plan.changes.length > 1) this.dialog = { kind: 'restructure', title, place, plan, apply }
    else apply()
    return null
  }
  deletePlace(place: 'folder' | 'col', owner: string, path: string) {
    if (this.blocked([this.accOf(place, owner).id]) || this.stranded(place, owner, path).length) return
    const gone = new Set(this.siblings(place, owner).filter((p) => within(p.path, path)).map((p) => p.id))
    const up = this.siblings(place, owner).find((p) => p.path === parent(path) && !p.readOnly)?.id ?? null
    this.commit(`${leaf(path)} deleted`, () => {
      for (const i of this.items) {
        if (i.folder && gone.has(i.folder)) i.folder = up
        if (i.cols.some((c) => gone.has(c))) { i.cols = i.cols.filter((c) => !gone.has(c)); if (up && !i.cols.includes(up)) i.cols.push(up) }
      }
      this.places = this.places.filter((p) => !gone.has(p.id))
    }, place === 'folder')
    if (this.scope.kind === 'place' && !this.placeExists(this.scope)) {
      const p = parent(path)
      this.go(p ? { kind: 'place', place, owner, path: p } : place === 'col' ? { kind: 'org', org: owner } : { kind: 'vault', acc: owner })
    }
  }
  canDrop(d: Dest): boolean {
    const g = this.drag
    if (!g) return false
    if (g.kind === 'items') return d.kind !== 'col' || (!!d.path && this.canFile(d))
    return d.kind === g.place && d.owner === g.owner && parent(g.path) !== d.path && !within(d.path, g.path)
  }
  drop(d: Dest) {
    const g = this.drag
    if (!g || !this.canDrop(d)) return
    this.drag = null
    if (g.kind === 'items') this.requestMove(g.ids, d)
    else { const err = this.movePlace(g.place, g.owner, g.path, join(d.path, leaf(g.path))); if (err) this.say(err) }
  }

  // ---------- what agents may use
  async loadAgents() { if (this.real) this.agents = await live.agentsState() }
  private agentSide(place: 'folder' | 'col', owner: string, path: string): PairSide | null {
    const p = this.places.find((x) => x.kind === place && x.owner === owner && x.path === path), acc = this.accOf(place, owner).id
    return p ? { acc, kind: place, place: p.id.slice(acc.length + 1) } : null
  }
  agentsHave(place: 'folder' | 'col', owner: string, path: string) { const s = this.agentSide(place, owner, path); return !!s && !!this.agents?.places.some((x) => x.acc === s.acc && x.kind === s.kind && x.place === s.place) }
  /** Shared by itself, not through its folder. */
  agentsHaveItem = (id: string) => !!this.agents?.places.some((x) => x.kind === 'item' && `${x.acc}:${x.place}` === id)
  async shareItemsWithAgents(ids: string[], on: boolean) {
    const list = ids.map((id) => this.itemById.get(id)).filter((i): i is Item => !!i)
    try { for (const i of list) await live.agentsShare({ acc: i.acc, kind: 'item', place: i.id.slice(i.acc.length + 1) }, on) } catch (e) { return this.say(String(e)) } finally { await this.loadAgents() }
    const what = list.length === 1 ? list[0].name : s(list.length, 'item')
    if (on && !this.agents?.on) this.dialog = { kind: 'settings' as const, at: 'agents' }
    else if (on) this.say(`Agents can ask to use ${what}`)
    else { const still = list.filter((i) => this.sharedWithAgents(i)).length; this.say(still ? `${still === 1 && list.length === 1 ? what : s(still, 'item')} can still be used through a shared folder` : `${what} ${list.length === 1 ? 'is' : 'are'} no longer shared with agents`) }
  }
  sharedWithAgents(i: Item) {
    if (this.agentsHaveItem(i.id)) return true
    const tops = (this.agents?.places ?? []).map((x) => this.placeById.get(`${x.acc}:${x.place}`)).filter((p): p is Place => !!p)
    return [i.folder, ...i.cols].map((id) => (id ? this.placeById.get(id) : null)).some((p) => p && tops.some((t) => t.kind === p.kind && t.owner === p.owner && within(p.path, t.path)))
  }
  async shareWithAgents(place: 'folder' | 'col', owner: string, path: string, on: boolean) {
    const s = this.agentSide(place, owner, path)
    if (!s) return this.say(`${path} is only part of longer folder names. Create it as a folder first.`)
    try { await live.agentsShare(s, on); await this.loadAgents() } catch (e) { return this.say(String(e)) }
    if (on && !this.agents?.on) this.dialog = { kind: 'settings' as const, at: 'agents' }
    else this.say(on ? `Agents can ask to use what's in ${leaf(path)}` : `${leaf(path)} is no longer shared with agents`)
  }

  // ---------- folders kept the same in two vaults
  /** Both vaults are open and can be changed. */
  ready = (p: Pair) => p.sides.every((x) => this.isOpen(x.acc) && this.canWrite(x.acc))
  pairOf = (place: string) => this.pairs.find((p) => p.sides.some((x) => `${x.acc}:${x.place}` === place))
  /** Where one side is. Folder names are unknown while a vault is locked. */
  sideName(x: AgentSide) { if (x.kind === 'item') { const a = this.accounts.find((y) => y.id === x.acc), i = this.itemById.get(`${x.acc}:${x.place}`); return { vault: `${a?.name ?? ''}, single item`, line: a?.line, path: i?.name ?? '', locked: !a || a.locked } }
    const a = this.accounts.find((y) => y.id === x.acc), p = this.placeById.get(`${x.acc}:${x.place}`); return { vault: a?.name ?? '', line: a?.line, path: p ? (p.kind === 'col' ? `${this.org(p.owner).name}/${p.path}` : p.path) : '', locked: !a || a.locked } }
  askPair(place: 'folder' | 'col', owner: string, path: string) {
    if (this.blocked([this.accOf(place, owner).id])) return
    const p = this.places.find((x) => x.kind === place && x.owner === owner && x.path === path)
    if (!p) return this.say(`${path} is only part of longer folder names. Create it as a folder first.`)
    this.dialog = { kind: 'pair', from: $state.snapshot(p) as Place }
  }
  /** Starts syncing. `to` is an existing place, or a new folder to make first. Returns why it failed, if it did. */
  async startPair(from: PairSide, to: { side: PairSide; path: string }): Promise<string | null> {
    try {
      const { side } = to
      if (!side.place) {
        const x = await this.act(side.acc, () => live.change(side.acc, [{ op: 'addFolder', ref: 'new', path: to.path }]), true)
        if (typeof x === 'string') return x
        side.place = x.made.get(`${side.acc}:new`)!.slice(side.acc.length + 1)
      }
      const id = await live.pairAdd([from, side])
      this.pairs = await live.pairs()
      void this.runPair(id, true)
      return null
    } catch (e) { return String(e) }
  }
  async stopPair(id: string) { try { await live.pairRemove(id); this.pairs = await live.pairs(); this.say('Stopped syncing. Both folders keep their items.') } catch (e) { this.say(String(e)) } }
  /** Waits for other work to finish, so a sync always starts from what the server has now. */
  private pairSoon() { if (!this.real || !this.pairs.length) return; clearTimeout(this.pairTimer); this.pairTimer = window.setTimeout(() => void this.autoPair(), 1200) }
  private async autoPair() {
    const todo = this.pairs.filter(this.ready)
    if (!todo.length) return
    if (this.saving || this.syncing.length || this.pairing) return this.pairSoon()
    for (const p of todo) if (this.ready(p)) await this.runPair(p.id)
  }
  /** `loud` says so even when there was nothing to do. */
  async runPair(id: string, loud = false, sure = false) {
    if (this.pairing) { if (loud) this.say('Still syncing the folders'); return }
    const before = this.pairs.find((p) => p.id === id)
    if (!before || !this.ready(before)) { if (loud) this.say('Unlock both vaults first'); return }
    this.pairing = id
    let r: PairReport | null = null, bad = ''
    try { r = await live.pairRun(id, sure); bad = r.problem ?? '' } catch (e) { bad = String(e) }
    this.pairing = null
    try { this.pairs = await live.pairs() } catch { /* the list stays as it was */ }
    if (bad) { if (loud || bad !== before.problem) this.say(`Folder sync stopped: ${bad}`) }
    else if (r) {
      const n = (x: [number, number]) => x[0] + x[1], did = ([['copied', n(r.copied)], ['updated', n(r.updated)], ['moved', n(r.moved)], ['moved to trash', n(r.trashed)]] as const).filter((x) => x[1])
      const kept = r.clashes.length && before.last ? ` ${r.clashes.length === 1 ? `${r.clashes[0]} had` : `${r.clashes.length} items had`} changed in both vaults, so the newer version was kept.` : ''
      if (r.waiting && (loud || r.waiting !== before.waiting)) this.say(`Folder sync wants to delete ${s(r.waiting, 'item')}. Check it under Settings, Folder sync.`)
      else if (did.length) this.say(`Folders synced: ${did.map(([w, c]) => `${c} ${w}`).join(', ')}.${kept}`)
      else if (loud) this.say('Folders already match')
    }
  }

  // ---------- accounts
  /** Drops everything read from one real vault, leaving only its name in the sidebar. */
  private forget(id: string) {
    if (!this.real) return
    // Leave places inside this vault before their owners disappear.
    if (this.scope.kind !== 'vault' && this.scopeAcc(this.scope)?.id === id) this.scope = { kind: 'vault', acc: id }
    if (this.current?.acc === id) this.active = null
    const orgs = new Set(this.orgs.filter((o) => o.acc === id).map((o) => o.id))
    this.items = this.items.filter((i) => i.acc !== id)
    this.places = this.places.filter((p) => p.owner !== id && !orgs.has(p.owner))
    this.orgs = this.orgs.filter((o) => o.acc !== id)
    this.sends = this.sends.filter((x) => x.acc !== id)
    if (this.shut?.acc === id) this.shut = null
  }
  private fill(id: string, v: Vault, pair = false) {
    // an item may have moved into or out of a shared folder
    void this.loadAgents().catch(() => {})
    if (!pair) this.pairSoon()
    const gone = new Set(this.orgs.filter((o) => o.acc === id).map((o) => o.id))
    for (const o of v.orgs) gone.delete(o.id)
    if ((this.scope.kind === 'org' && gone.has(this.scope.org)) || (this.scope.kind === 'place' && gone.has(this.scope.owner))) this.scope = { kind: 'vault', acc: id }
    const mine = new Set([id, ...this.orgs.filter((o) => o.acc === id).map((o) => o.id)])
    this.orgs = [...this.orgs.filter((o) => o.acc !== id), ...v.orgs]
    this.places = [...this.places.filter((p) => !mine.has(p.owner)), ...v.places]
    this.items = [...this.items.filter((i) => i.acc !== id), ...v.items]
    this.sends = [...this.sends.filter((x) => x.acc !== id), ...v.sends]
    this.premium[id] = v.premium
    if (this.shut?.acc === id && !this.itemById.get(this.shut.id)?.opened) this.shut = null
    if (this.scope.kind === 'place' && !this.placeExists(this.scope)) this.scope = { kind: 'vault', acc: id }
    if (this.active && !this.itemById.has(this.active)) this.active = null
    this.sel = this.sel.filter((x) => this.itemById.has(x))
  }
  /** One step of unlocking a real vault. Returns what is needed next, or null once it is open. */
  async advance(id: string, step: Promise<Reply>): Promise<Exclude<Reply, { state: 'open' }> | null> {
    const r = await step
    if (r.state !== 'open') return r
    this.fill(id, r.vault)
    this.unlock(id)
    void this.sync([id], true)
    return null
  }
  lock(id: string) {
    this.guard(() => {
      this.acc(id).locked = true
      // Undo snapshots hold decrypted items, so locking discards them.
      this.undoStack = []
      this.saved = this.saved.filter((u) => u.patches.every((p) => p.acc !== id))
      if (this.toast?.undo) this.toast = null
      this.sel = this.sel.filter((x) => this.itemById.get(x)?.acc !== id)
      if (this.current?.acc === id) this.active = null
      if (this.real) { void live.lock([id]); this.forget(id) }
    })
  }
  lockAll() {
    this.draft = null; this.dialog = null; this.palette = false; this.menu = null; this.edit = null
    for (const a of this.accounts) a.locked = true
    if (this.real) { void live.lock(this.accounts.map((a) => a.id)); for (const a of this.accounts) this.forget(a.id) }
    this.undoStack = []; this.saved = []; this.toast = null; this.sel = []; this.active = null; this.query = ''; this.resume = null
  }
  unlock(id: string) { this.acc(id).locked = false; this.acc(id).synced = Date.now(); this.open['v:' + id] = true; this.say(`${this.acc(id).name} unlocked`) }
  async sync(ids = this.unlocked.map((a) => a.id), quiet = false) {
    if (this.real) {
      const todo = ids.filter((id) => !this.syncing.includes(id))
      this.syncing = [...this.syncing, ...todo]
      const bad: string[] = []
      await Promise.all(todo.map(async (id) => {
        const open = () => this.accounts.find((a) => a.id === id && !a.locked)
        try { const v = await live.sync(id); const a = open(); if (a) { this.fill(id, v); a.synced = Date.now() } }
        catch (e) { const a = open(); if (a) { bad.push(`${a.name} did not sync: ${e}`); this.selfLocked(id, e) } }
        this.syncing = this.syncing.filter((x) => x !== id)
      }))
      if (bad.length) this.say(bad.join(' '))
      else if (!quiet && todo.length) this.say(`${s(todo.length, 'vault')} synced`)
      return
    }
    if (this.syncing.length) return
    this.syncing = ids
    await new Promise((r) => setTimeout(r, 900))
    for (const id of ids) this.acc(id).synced = Date.now()
    this.syncing = []
    this.say(ids.length === 1 ? `${this.acc(ids[0]).name} synced` : `${s(ids.length, 'vault')} synced`)
  }
  async addAccount(name: string, email: string, server: string, engine: Engine): Promise<string | null> {
    const lines = ['orange', 'violet', 'sky', 'red', 'green'] as const
    const id = crypto.randomUUID()
    const line = lines.find((l) => !this.accounts.some((a) => a.line === l)) ?? lines[this.accounts.length % 5]
    if (this.real) {
      try { const a = await live.add(name, email, server, line, engine); this.accounts.push(a); this.go({ kind: 'vault', acc: a.id }); return null } catch (e) { return String(e) }
    }
    this.accounts.push({ id, name, email, server, line, locked: false, synced: Date.now() })
    this.open['v:' + id] = true
    this.go({ kind: 'vault', acc: id })
    this.say(`${name} added`)
    return null
  }
  removeAccount(id: string) {
    this.guard(async () => {
      if (this.real) try { await live.remove(id) } catch (e) { return this.say(String(e)) }
      const name = this.acc(id).name
      const orgs = new Set(this.orgs.filter((o) => o.acc === id).map((o) => o.id))
      this.scope = { kind: 'all' }; this.active = null; this.sel = []; this.undoStack = []; this.saved = this.saved.filter((u) => u.patches.every((p) => p.acc !== id))
      this.items = this.items.filter((i) => i.acc !== id)
      this.places = this.places.filter((p) => p.owner !== id && !orgs.has(p.owner))
      this.orgs = this.orgs.filter((o) => o.acc !== id)
      this.accounts = this.accounts.filter((a) => a.id !== id)
      this.pairs = this.pairs.filter((p) => p.sides.every((x) => x.acc !== id))
      this.say(`${name} signed out`)
    })
  }
  reset() {
    const d = fresh()
    this.scope = { kind: 'all' }; this.sel = []; this.active = null; this.draft = null; this.query = ''; this.undoStack = []
    this.accounts = d.accounts; this.orgs = d.orgs; this.places = d.places; this.items = d.items
    this.dialog = null; this.say('Demo data reset')
  }
}
export const store = new Store()

export function ago(t: number, now = Date.now()): string {
  const m = Math.floor((now - t) / 60000)
  if (m < 1) return 'now'
  if (m < 60) return `${m} min`
  if (m < 1440) return `${Math.floor(m / 60)} h`
  const d = Math.floor(m / 1440)
  return d < 31 ? `${d} d` : d < 365 ? `${Math.floor(d / 30.4)} mo` : `${Math.floor(d / 365)} y`
}
