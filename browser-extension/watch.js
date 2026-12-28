// Runs in every page once the person asked to be offered new logins. Tells the extension what was typed when a form is sent.
(() => {
  if (top !== self || globalThis.__vaultDesktop) return
  globalThis.__vaultDesktop = true
  let last = ''
  const look = () => {
    const l = readPage(), now = JSON.stringify(l)
    if (now === last || !(l.password || l.username)) return
    last = now
    try { void chrome.runtime.sendMessage({ do: 'seen', ...l }) } catch { /* the extension was updated while this page was open */ }
  }
  addEventListener('submit', (e) => e.isTrusted && look(), true)
  // many pages have no real form, only a button
  addEventListener('click', (e) => { if (e.isTrusted && e.composedPath().some((x) => x.matches?.('button, [type=submit], [role=button]'))) look() }, true)
  addEventListener('keydown', (e) => { if (e.isTrusted && e.key === 'Enter' && e.composedPath()[0]?.matches?.('input')) look() }, true)
})()
