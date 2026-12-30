// What agents may use, on two computers with one Bitwarden account: the debug .exe with two data folders, one at a time.
// Usage: node tests/live-agent-sync.cjs [playwright module path]
const { chromium } = require(process.argv[2] || 'playwright')
const { spawn, spawnSync } = require('child_process'), http = require('http'), fs = require('fs'), os = require('os'), path = require('path')
const make = require('../../rbw-windows/tests/server.cjs'), A = make(4, true, 'sam@example.com'), NOTE = 'Vault Desktop settings'
const srv = http.createServer((q, r) => { q.url = q.url.replace(/^\/[^/]+/, ''); if (q.method !== 'GET' && /ciphers/.test(q.url)) { writes++; if (refuse) { r.writeHead(400, { 'content-type': 'application/json' }); return r.end('{"message":"The server said no."}') } } A.srv.emit('request', q, r) })
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vault-desktop-as-')), prefix = `vdas${process.pid}`, rbw = path.resolve('src-tauri/target/debug/rbw/rbw.exe')
const note = () => A.ciphers.filter((c) => c.name && A.open(c).name === NOTE && !c.deletedDate), lines = () => A.open(note()[0]).notes.split('\n').filter((l) => /^(folder|item|col) /.test(l)).length
let app, p, fail = 0, writes = 0, refuse = false
const until = async (f, why) => { for (let n = 0; n < 60; n++) { if (await f()) return; await new Promise((r) => setTimeout(r, 100)) } throw new Error('never happened: ' + why) }
const stop = async () => { if (app && app.exitCode === null) { const g = new Promise((r) => app.on('exit', r)); app.kill(); await g } }
async function start(pc) {
  // the browser part of a closed app can hold the port a little longer, and the next one would start without it
  await stop(); for (let n = 0; n < 100; n++) { if (await fetch('http://127.0.0.1:9343/json/version').then(() => false, () => true)) break; await new Promise((r) => setTimeout(r, 100)) }
  const home = path.join(dir, pc), fresh = !fs.existsSync(home)
  app = spawn('src-tauri/target/debug/vault-desktop.exe', { env: { ...process.env, VAULT_DESKTOP_DIR: path.join(home, 'data'), WEBVIEW2_USER_DATA_FOLDER: path.join(home, 'web'), VAULT_DESKTOP_HELLO: 'yes', VAULT_DESKTOP_RBW_PREFIX: `${prefix}${pc}-`, VAULT_DESKTOP_RBW_SERVER: `http://127.0.0.1:${srv.address().port}/{email}`, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9343' } }); p = null
  for (let n = 0; n < 24 && !p; n++) { await new Promise((r) => setTimeout(r, 400)); try { const b = await chromium.connectOverCDP('http://127.0.0.1:9343'), q = b.contexts()[0].pages()[0]; q.setDefaultTimeout(5000); await q.locator('h1').waitFor(); p = q } catch {} }
  if (fresh) { await p.getByRole('button', { name: 'Add account' }).last().click(); await p.getByLabel('Email').fill(A.EMAIL); await p.getByLabel('Name in the sidebar').fill('Mine'); await p.locator('footer').getByRole('button', { name: 'Add account' }).click() } else await p.getByRole('treeitem', { name: /^Mine/ }).click()
  await p.getByLabel('Master password').fill(A.PASS); await p.keyboard.press('Enter'); await row('Item 0').waitFor(); await p.getByText('All vaults', { exact: true }).first().click()
}
const btn = (name) => p.getByRole('button', { name, exact: true }), row = (n) => p.locator('#items [role=option]').filter({ has: p.getByText(n, { exact: true }) })
const pick = async (x, m) => { await x.click({ button: 'right' }); await p.getByRole('menuitem', { name: m }).click() }, home = () => p.locator('[role=treeitem][title="Home"]').first()
const sheet = async (f) => { await btn('Settings').click(); await p.locator('dialog nav').getByRole('button', { name: 'Agent access' }).click(); await p.getByRole('heading', { name: 'Agent access' }).waitFor(); const x = await f(); await p.keyboard.press('Escape'); await p.locator('dialog').waitFor({ state: 'detached' }); return x }
const shared = () => p.locator('.pane section', { hasText: 'Shared with agents' }).locator('.list .row').filter({ has: p.getByRole('button', { name: /^Stop sharing/ }) }).locator('.tx > :first-child').allInnerTexts(), sync = async () => { await btn('Sync all vaults').click().catch(() => p.locator('header button').nth(1).click()) }
const eq = (a, b) => { const [x, y] = [a, b].map((v) => JSON.stringify(v)); if (x !== y) throw new Error(`got ${x}, wanted ${y}`) }
const t = async (name, f) => { try { await f(); console.log('ok   ' + name) } catch (e) { fail++; console.log('FAIL ' + name + '\n     ' + e.message.split('\n').slice(0, 5).join('\n     ')); await p.screenshot({ path: `.impeccable/review/agent-sync-fail-${fail}.png` }).catch(() => {}); for (let n = 0; n < 3; n++) await p.keyboard.press('Escape').catch(() => {}) } }
srv.listen(0, '127.0.0.1', async () => {
  try {
    await start('one')
    await t('the list is kept in one note in the vault', async () => { await sheet(async () => { await btn('Turn on').click(); await btn('Turn off').waitFor() }); await pick(home(), 'Let agents use this'); await until(() => note().length === 1 && lines() === 1, 'note made'); await row(NOTE).waitFor(); await pick(row('Item 0'), 'Let agents use this'); await until(() => lines() === 2, 'item added'); eq(note().length, 1) })
    await t('agents cannot see the note', async () => { await row(NOTE).click({ button: 'right' }); await p.getByRole('menuitem', { name: 'Move' }).first().waitFor(); eq(await p.getByRole('menuitem', { name: 'Let agents use this' }).count(), 0); await p.keyboard.press('Escape'); const x = spawnSync(path.resolve('agent-cli/target/debug/vault-agent.exe'), ['find']); const names = JSON.parse(x.stdout).items.map((i) => i.name); eq([names.includes('Item 0'), names.includes(NOTE)], [true, false]) })
    await t('a choice of how to ask is kept with the list', async () => { await sheet(async () => { await p.getByLabel('How to ask about Item 0').selectOption('click'); await until(() => /ask-click item /.test(A.open(note()[0]).notes), 'kept') }); eq(lines(), 2) })
    await start('two')
    await t('another computer has the list, but agents stay off there', async () => { eq(await sheet(async () => { await btn('Turn on').waitFor(); await btn('Turn on').click(); await p.getByText('Your other computers get this list').waitFor(); await p.screenshot({ path: '.impeccable/review/agents-synced.png' }); const how = await p.getByLabel('How to ask about Item 0').inputValue(); return [...(await shared()).sort(), how] }), ['Home', 'Item 0', 'click']) })
    await t('what is taken away there', async () => { const n = lines(); await pick(home(), 'Stop sharing with agents'); await until(() => lines() === n - 1, 'note changed') })
    await start('one')
    await t('is gone here too, and a rule made up in the note does nothing', async () => { await p.waitForTimeout(600); eq((await sheet(shared)), ['Item 0']) })
    await t('a refused save is explained, not repeated, and made good later', async () => {
      const n = lines(); refuse = true; writes = 0; await pick(row('Item 2'), 'Let agents use this'); await sheet(async () => { await p.getByText(/isn't saved in Bitwarden yet/).waitFor() }); await p.waitForTimeout(1200); eq([lines(), writes], [n, 1]); refuse = false
      await sync(); await until(() => lines() === n + 1, 'saved after a sync'); await sheet(async () => { await p.getByText(/isn't saved in Bitwarden yet/).waitFor({ state: 'detached' }) }) })
    await t('deleting the note stops all sharing', async () => { await row(NOTE).click(); await p.keyboard.press('Delete'); await until(() => note().length === 0, 'trashed'); await p.waitForTimeout(800); eq([await sheet(shared), note().length], [[], 0]) })
  } catch (e) { fail++; console.log('FAIL', e.message) }
  await stop()
  for (const d of fs.readdirSync(process.env.LOCALAPPDATA).filter((d) => d.startsWith('rbw-' + prefix))) { spawnSync(rbw, ['stop-agent'], { env: { ...process.env, RBW_PROFILE: d.slice(4) } }); for (const r of [process.env.LOCALAPPDATA, process.env.APPDATA]) fs.rmSync(path.join(r, d), { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }) }
  await new Promise((r) => setTimeout(r, 600)); try { fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }) } catch (e) { console.log('left behind, remove it by hand: ' + dir) }
  console.log(fail + ' failed'); process.exit(fail ? 1 : 0)
})
