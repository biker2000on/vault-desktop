const main = document.querySelector('main')
const send = (m) => chrome.runtime.sendMessage(m)
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text) e.textContent = text; return e }
const button = (text, run) => { const b = el('button', 'act', text); b.onclick = run; return b }
const show = (...what) => {
  main.className = ''
  main.replaceChildren(...what)
  // it can open while someone is still typing, so Enter must not save or fill anything then
  ;(main.querySelector('.keep b') ?? main.querySelector('button'))?.focus()
}
const names = (l) => (l.length < 2 ? l.join('') : `${l.slice(0, -1).join(', ')} and ${l.at(-1)}`)

/** Deals with everything that isn't an answer. */
function stopped(r) {
  if (!r) show(el('p', 'bad', 'The extension did not answer. Close this and try again.'))
  else if (r.need === 'app') show(el('p', '', 'Vault Desktop isn\'t running, or filling in browsers is turned off. Open the app and look under Settings, Browser filling.'))
  else if (r.need === 'on') show(el('p', '', 'Filling in browsers is turned off. Turn it on in Vault Desktop, under Settings, Browser filling.'))
  else if (r.need === 'connect') show(el('p', '', 'Connect this browser once. Vault Desktop asks you to confirm it.'), button('Connect', async () => { show(el('p', '', 'Confirm in Vault Desktop, then open this again.')); const c = await send({ do: 'connect' }); if (c?.ok) list(); else stopped(c) }))
  else if (r.error) show(el('p', 'bad', r.error))
  else return false
  return true
}
async function fill(ref) {
  const r = await send({ do: 'fill', ref })
  if (stopped(r)) return
  if (r.filled.length) return window.close()
  show(el('p', '', 'There is no sign-in form on this page that could be filled.'), button('Back', list))
}
async function copyCode(ref, b) {
  const r = await send({ do: 'get', ref })
  if (stopped(r)) return
  if (!r.code) return void (b.textContent = 'No code')
  await navigator.clipboard.writeText(r.code)
  b.textContent = 'Copied'
}
const anywhere = { origins: ['https://*/*', 'http://*/*'] }
/** Asks whether to keep what was typed on the page. */
function keep(t) {
  const box = el('form', 'keep'), user = el('input'), where = el('select'), note = el('p', 'bad'), l = el('label', '', 'Username'), w = el('label', '', 'Save as')
  user.value = t.username; user.autocomplete = 'off'; user.spellcheck = false
  for (const i of t.items) where.append(new Option(`New password for ${i.name || i.username} (${i.vault})`, 'ref ' + i.ref))
  for (const v of t.vaults) where.append(new Option(`New login in ${v.name}`, 'acc ' + v.id))
  // only a sure match is chosen for the person: overwriting the wrong login is worse than one more click
  const sure = t.username ? (t.items.length === 1 ? 'ref ' + t.items[0].ref : !t.items.length && t.vaults.length === 1 ? 'acc ' + t.vaults[0].id : '') : ''
  if (!sure) { const o = new Option('Choose…', ''); o.disabled = true; where.prepend(o) }
  where.value = sure; where.required = true
  l.append(user); w.append(where)
  const yes = el('button', 'act', 'Save'), no = el('button', 'code', 'Not now'), go = el('div', 'go')
  no.type = 'button'; go.append(yes, no)
  const title = el('b', '', `Save this login for ${new URL(t.origin).hostname}?`), since = performance.now()
  title.tabIndex = -1
  box.append(title, l, w, note, go)
  no.onclick = async () => { await send({ do: 'dismiss' }); box.remove(); main.querySelector('button')?.focus() }
  box.onsubmit = async (e) => {
    e.preventDefault()
    if (performance.now() - since < 600) return
    yes.disabled = true; yes.textContent = 'Saving…'
    const [k, id] = [where.value.slice(0, 3), where.value.slice(4)]
    const r = await send({ do: 'save', username: user.value, [k]: id })
    if (r?.ok) { box.replaceChildren(el('b', '', 'Saved')); setTimeout(() => window.close(), 900); return }
    yes.disabled = false; yes.textContent = 'Save'; note.textContent = r?.error ?? 'Vault Desktop did not answer.'
  }
  return box
}
/** The switch for being asked without opening this first. The browser asks for the right to see every website. */
async function offers() {
  const l = el('label', 'offers'), c = el('input'), can = await chrome.permissions.contains(anywhere)
  c.type = 'checkbox'; c.checked = can && (await chrome.scripting.getRegisteredContentScripts({ ids: ['watch'] }).catch(() => [])).length > 0
  c.onchange = async () => { const on = c.checked; if (on && !(await chrome.permissions.request(anywhere))) return void (c.checked = false); await send({ do: 'watch', on }); if (!on) await chrome.permissions.remove(anywhere).catch(() => {}) }
  l.append(c, 'Offer to save logins I type')
  return l
}
/** Chrome doesn't give Ctrl+Shift+L to an extension by itself, nor when another one has it. The person can. */
async function taken() {
  const c = (await chrome.commands.getAll().catch(() => [])).find((x) => x.name === 'fill')
  if (!c || c.shortcut) return []
  const box = el('div', 'taken'), b = el('button', 'code', 'Set shortcut')
  b.onclick = () => { if (chrome.commands.openShortcutSettings) void chrome.commands.openShortcutSettings(); else void chrome.tabs.create({ url: 'chrome://extensions/shortcuts' }); window.close() }
  box.append(el('p', 'mut', 'The fill shortcut has no keys yet. Set it to Ctrl+Shift+L once.'), b)
  return [box]
}
async function list() {
  const [r, t, o, k] = await Promise.all([send({ do: 'list' }), send({ do: 'typed' }).catch(() => null), offers(), taken()])
  if (stopped(r)) return
  const ask = t?.state === 'new' && t.vaults.length ? [keep(t)] : []
  const open = button('Open Vault Desktop', () => { void send({ do: 'show' }); window.close() })
  const shut = r.locked.length ? `${names(r.locked)} ${r.locked.length > 1 ? 'are' : 'is'} locked.` : ''
  if (!r.items.length) return show(...ask, el('p', '', `No login is saved for ${r.site}.`), ...(shut ? [el('p', 'mut', shut)] : []), open, o, ...k)
  const rows = r.items.map((i) => {
    const row = el('div', 'row'), f = el('button', 'fill')
    f.append(el('b', '', i.name || 'Untitled'), el('span', 'mut', i.closed ? 'Asks for your master password in the app' : [i.username, i.vault].filter(Boolean).join(', ')))
    f.disabled = i.closed
    f.onclick = () => fill(i.ref)
    row.append(f)
    if (i.code && !i.closed) { const c = el('button', 'code', 'Copy code'); c.setAttribute('aria-label', `Copy code for ${i.name}`); c.onclick = () => copyCode(i.ref, c); row.append(c) }
    return row
  })
  if (shut) rows.push(el('p', 'mut note', shut))
  show(...ask, ...rows, o, ...k)
  main.className = 'list'
}
main.addEventListener('keydown', (e) => {
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
  if (!step) return
  e.preventDefault()
  const all = [...main.querySelectorAll('.fill:not(:disabled)')], at = all.indexOf(document.activeElement.closest('.row')?.querySelector('.fill'))
  all[(at + step + all.length) % all.length]?.focus()
})
list()
