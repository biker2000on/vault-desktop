// Talks to Vault Desktop. The popup closes as soon as another window comes up, so everything that takes time happens here.
// Firefox loads both files itself
if (typeof importScripts === 'function') importScripts('fill.js')
const HOST = 'com.vaultdesktop.fill'

function ask(msg) {
  return new Promise((done) => {
    // an open port keeps this worker alive while the person decides
    const port = chrome.runtime.connectNative(HOST)
    port.onMessage.addListener((m) => { done(m); port.disconnect() })
    port.onDisconnect.addListener(() => done({ need: 'app', why: chrome.runtime.lastError?.message }))
    port.postMessage(msg)
  })
}
const token = async () => (await chrome.storage.local.get('token')).token
const page = async () => (await chrome.tabs.query({ active: true, currentWindow: true }))[0]

/** How long a login someone typed is remembered, in memory only. */
const KEEP = 5 * 60_000
const offer = async (l) => ask({ do: 'offer', token: await token(), url: l.origin + '/', username: l.username, password: l.password })
const drop = async (tab) => { await chrome.storage.session.remove('t' + tab); await chrome.action.setBadgeText({ tabId: tab, text: '' }).catch(() => {}); await paint(tab).catch(() => {}) }
const anywhere = { origins: ['https://*/*', 'http://*/*'] }
/** Forgets what is too old. An alarm does it, because a timer ends with this worker, which the browser stops when idle. */
async function sweep() {
  const all = Object.entries(await chrome.storage.session.get(null)).filter(([k]) => /^t\d+$/.test(k))
  for (const [k, x] of all) if (Date.now() - x.at >= KEEP) await drop(Number(k.slice(1)))
  if (all.some(([, x]) => Date.now() - x.at < KEEP)) await chrome.alarms.create('sweep', { delayInMinutes: 1 })
}
async function remember(k, x) { await chrome.storage.session.set({ [k]: x }); await chrome.alarms.create('sweep', { delayInMinutes: 1 }) }
chrome.alarms.onAlarm.addListener(() => void sweep())
void sweep()
/** Looks for sign-ins on every website. Only after the person allowed that in the browser. */
async function watch() {
  if (!(await chrome.permissions.contains(anywhere))) return
  await chrome.scripting.unregisterContentScripts({ ids: ['watch'] }).catch(() => {})
  await chrome.scripting.registerContentScripts([{ id: 'watch', matches: anywhere.origins, js: ['fill.js', 'watch.js'], runAt: 'document_idle', persistAcrossSessions: true }])
}
/** A page's own script can't send this, only ours inside the page. It still can't choose another website. */
async function seen(m, from) {
  // pages that were open when the person turned this off still have our script
  if (!(await chrome.scripting.getRegisteredContentScripts({ ids: ['watch'] })).length) return
  const origin = new URL(from.url).origin
  if (from.frameId !== 0 || !/^https?:/.test(origin) || typeof m.password !== 'string' || typeof m.username !== 'string') return
  const k = 't' + from.tab.id, { [k]: old } = await chrome.storage.session.get(k)
  // some websites ask for the username on a page of its own
  const username = m.username || (old?.origin === origin && Date.now() - old.at < KEEP ? old.username : '') || ''
  if (!m.password) { if (username) await remember(k, { origin, username, password: '', at: Date.now() }); return }
  const login = { origin, username, password: m.password, at: Date.now() }
  const r = await offer(login)
  if (r.state !== 'new' || !r.vaults.length) return
  await remember(k, login)
  await chrome.action.setBadgeBackgroundColor({ color: '#14286e' })
  await chrome.action.setBadgeText({ tabId: from.tab.id, text: '+' })
}
// Firefox closes the popup while it asks, so the answer may only arrive here
chrome.permissions.onAdded.addListener(() => void watch())
chrome.tabs.onRemoved.addListener((tab) => void chrome.storage.session.remove('t' + tab))
chrome.tabs.onUpdated.addListener(async (tab, what) => {
  // a new page clears the mark, but the login is still waiting
  if (what.status !== 'complete') return
  const k = 't' + tab, { [k]: x } = await chrome.storage.session.get(k)
  if (!x?.password) return
  if (Date.now() - x.at >= KEEP) return drop(tab)
  await chrome.action.setBadgeText({ tabId: tab, text: '+' }).catch(() => {})
  // asks once by itself, and only after the website moved on, when a mistyped password is less likely
  if (x.asked) return
  await chrome.storage.session.set({ [k]: { ...x, asked: true } })
  if ((await page())?.id === tab) await chrome.action.openPopup?.().catch(() => {})
})

/** Shows how many logins fit the page in front. Only the app knows, and it answers with a number. */
async function paint(id) {
  const waiting = async () => { const { ['t' + id]: x } = await chrome.storage.session.get('t' + id); return x?.password && Date.now() - x.at < KEEP }
  const tab = await chrome.tabs.get(id).catch(() => null), mine = await token()
  if (!tab?.active || !mine || !/^https?:/.test(tab.url ?? '') || await waiting()) return
  const r = await ask({ do: 'count', token: mine, url: tab.url })
  // the person may have moved on while the app was looking
  if ((await chrome.tabs.get(id).catch(() => null))?.url !== tab.url || await waiting()) return
  await chrome.action.setBadgeBackgroundColor({ color: '#14286e' })
  await chrome.action.setBadgeText({ tabId: id, text: r.count ? (r.count > 99 ? '99+' : String(r.count)) : '' }).catch(() => {})
}
const paintFront = async (windowId) => { for (const t of await chrome.tabs.query({ active: true, ...(windowId ? { windowId } : {}) })) await paint(t.id).catch(() => {}) }
chrome.tabs.onActivated.addListener(({ tabId }) => void paint(tabId).catch(() => {}))
chrome.tabs.onUpdated.addListener((tab, what) => { if (what.url || what.status === 'complete') void paint(tab).catch(() => {}) })
// back from unlocking the vault, for one
chrome.windows.onFocusChanged.addListener((w) => { if (w > 0) void paintFront(w) })
chrome.runtime.onStartup.addListener(() => void paintFront())
chrome.runtime.onInstalled.addListener(() => void paintFront())

async function fillTab(tab, ref) {
  const r = await ask({ do: 'get', token: await token(), url: tab.url, ref })
  if (r.error || r.need) return r
  // Without more rights than this tab, Chrome only lets us into frames of the page's own website.
  const all = await chrome.scripting.executeScript({ target: { tabId: tab.id, allFrames: true }, func: fillPage, args: [new URL(tab.url).origin, r] })
  const did = all.map((x) => x.result).filter(Boolean)
  if (did.some((x) => x.moved)) return { error: 'The page changed. Try again.' }
  const filled = [...new Set(did.flatMap((x) => x.filled ?? []))]
  if (filled.length) {
    const { used = {} } = await chrome.storage.local.get('used')
    used[ref] = Date.now()
    await chrome.storage.local.set({ used: Object.fromEntries(Object.entries(used).sort((a, b) => b[1] - a[1]).slice(0, 300)) })
  }
  return { filled }
}
/** Runs in the page: whether the person is still in a field that was just filled, not on the next step of a sign-in. */
function stillThere() {
  let e = document.activeElement
  while (e?.shadowRoot?.activeElement) e = e.shadowRoot.activeElement
  return e?.tagName === 'INPUT' && e.value !== ''
}
/** The shortcut: fills the login used last on this website. Pressed again soon after, it takes the next one, like Bitwarden. */
async function shortcut(tab) {
  const more = () => chrome.action.openPopup?.().catch(() => {})
  const r = await ask({ do: 'list', token: await token(), url: tab?.url ?? '' })
  const open = (r.items ?? []).filter((i) => !i.closed)
  // the popup says what is wrong, or that nothing is saved
  if (!open.length) return void (await more())
  const { used = {} } = await chrome.storage.local.get('used'), { cycle: c } = await chrome.storage.session.get('cycle')
  let at = 0
  for (let n = 1; n < open.length; n++) if ((used[open[n].ref] ?? 0) > (used[open[at].ref] ?? 0)) at = n
  if (c && c.tab === tab.id && c.url === tab.url && Date.now() - c.at < 5000) {
    const was = open.findIndex((i) => i.ref === c.ref)
    const all = was < 0 ? [] : await chrome.scripting.executeScript({ target: { tabId: tab.id, allFrames: true }, func: stillThere })
    if (all.some((x) => x.result)) at = (was + 1) % open.length
    else if (was >= 0) at = was
  }
  const did = await fillTab(tab, open[at].ref)
  if (!did.filled?.length) return void (await more())
  await chrome.storage.session.set({ cycle: { tab: tab.id, url: tab.url, ref: open[at].ref, at: Date.now() } })
}
chrome.commands.onCommand.addListener((name, tab) => { if (name === 'fill') void (async () => shortcut(tab ?? await page()))().catch(() => {}) })

const actions = {
  async list() {
    const tab = await page()
    return ask({ do: 'list', token: await token(), url: tab?.url ?? '' })
  },
  async connect() {
    const r = await ask({ do: 'connect' })
    if (r.token) { await chrome.storage.local.set({ token: r.token }); void paintFront() }
    return r.token ? { ok: true } : r
  },
  async show() { return ask({ do: 'show', token: await token() }) },
  async fill({ ref }) {
    const tab = await page()
    return fillTab(tab, ref)
  },
  /** What was typed into this tab: seen while signing in, or still on the page now. */
  async typed() {
    const tab = await page()
    if (!tab?.id) return { state: 'same' }
    const { ['t' + tab.id]: kept } = await chrome.storage.session.get('t' + tab.id)
    let login = kept && kept.password && Date.now() - kept.at < KEEP ? kept : null
    if (!login) {
      try {
        const [x] = await chrome.scripting.executeScript({ target: { tabId: tab.id }, func: readPage })
        if (x?.result?.password) login = { ...x.result, origin: new URL(tab.url).origin }
      } catch { return { state: 'same' } }
    }
    if (!login) return { state: 'same' }
    const r = await offer(login)
    return r.state === 'new' ? { ...r, username: login.username, origin: login.origin } : r
  },
  async save({ username, ref, acc }) {
    const tab = await page(), k = 't' + tab.id
    const { [k]: kept } = await chrome.storage.session.get(k)
    let login = kept?.password ? kept : null
    if (!login) {
      const [x] = await chrome.scripting.executeScript({ target: { tabId: tab.id }, func: readPage })
      if (x?.result?.password) login = { ...x.result, origin: new URL(tab.url).origin }
    }
    if (!login) return { error: 'The password is no longer on the page.' }
    const r = await ask({ do: 'save', token: await token(), url: login.origin + '/', username, password: login.password, ref, acc })
    if (r.ok) await drop(tab.id)
    return r
  },
  async dismiss() { const tab = await page(); await drop(tab.id); return { ok: true } },
  async watch({ on }) { if (on) await watch(); else await chrome.scripting.unregisterContentScripts({ ids: ['watch'] }).catch(() => {}); return { ok: true } },
  async get({ ref }) { const tab = await page(); return ask({ do: 'get', token: await token(), url: tab.url, ref }) },
}
chrome.runtime.onMessage.addListener((m, from, reply) => {
  if (from.id === chrome.runtime.id && from.tab && m.do === 'seen') return void seen(m, from).catch(() => {})
  if (from.id !== chrome.runtime.id || from.tab || !Object.hasOwn(actions, m.do)) return
  actions[m.do](m).then(reply, (e) => reply({ error: String(e?.message ?? e) }))
  return true
})
