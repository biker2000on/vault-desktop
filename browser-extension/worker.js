// Talks to Vault Desktop. The popup closes as soon as another window comes up, so everything that takes time happens here.
importScripts('fill.js')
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

const actions = {
  async list() {
    const tab = await page()
    return ask({ do: 'list', token: await token(), url: tab?.url ?? '' })
  },
  async connect() {
    const r = await ask({ do: 'connect' })
    if (r.token) await chrome.storage.local.set({ token: r.token })
    return r.token ? { ok: true } : r
  },
  async show() { return ask({ do: 'show', token: await token() }) },
  async fill({ ref }) {
    const tab = await page()
    const r = await ask({ do: 'get', token: await token(), url: tab.url, ref })
    if (r.error || r.need) return r
    // Without more rights than this tab, Chrome only lets us into frames of the page's own website.
    const all = await chrome.scripting.executeScript({ target: { tabId: tab.id, allFrames: true }, func: fillPage, args: [new URL(tab.url).origin, r] })
    const did = all.map((x) => x.result).filter(Boolean)
    if (did.some((x) => x.moved)) return { error: 'The page changed. Try again.' }
    return { filled: [...new Set(did.flatMap((x) => x.filled ?? []))] }
  },
  async get({ ref }) { const tab = await page(); return ask({ do: 'get', token: await token(), url: tab.url, ref }) },
}
chrome.runtime.onMessage.addListener((m, from, reply) => {
  if (from.id !== chrome.runtime.id || from.tab || !Object.hasOwn(actions, m.do)) return
  actions[m.do](m).then(reply, (e) => reply({ error: String(e?.message ?? e) }))
  return true
})
