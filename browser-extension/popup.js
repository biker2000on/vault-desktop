const main = document.querySelector('main')
const send = (m) => chrome.runtime.sendMessage(m)
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text) e.textContent = text; return e }
const button = (text, run) => { const b = el('button', 'act', text); b.onclick = run; return b }
const show = (...what) => { main.className = ''; main.replaceChildren(...what); main.querySelector('button')?.focus() }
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
async function list() {
  const r = await send({ do: 'list' })
  if (stopped(r)) return
  const open = button('Open Vault Desktop', () => { void send({ do: 'show' }); window.close() })
  const shut = r.locked.length ? `${names(r.locked)} ${r.locked.length > 1 ? 'are' : 'is'} locked.` : ''
  if (!r.items.length) return show(el('p', '', `No login is saved for ${r.site}.`), ...(shut ? [el('p', 'mut', shut)] : []), open)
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
  show(...rows)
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
