// Drives the debug .exe with the real rbw against a local stand-in for Bitwarden's server. Usage: node tests/live-rbw.cjs [playwright module path]
// Build first: pnpm tauri build --debug --no-bundle
const { chromium } = require(process.argv[2] || 'playwright')
const { spawn, spawnSync } = require('child_process'), fs = require('fs'), os = require('os'), path = require('path')
const { srv, state, seen, ciphers, folders, plain, EMAIL, PASS } = require('../../rbw-windows/tests/server.cjs')(300)
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vault-desktop-rbw-')), out = '.impeccable/review/rbw-', prefix = `vdtest${process.pid}-`, rbw = path.resolve('src-tauri/target/debug/rbw/rbw.exe')
const profiles = () => fs.readdirSync(process.env.LOCALAPPDATA).filter((d) => d.startsWith('rbw-' + prefix))
const agentUp = () => profiles().some((d) => spawnSync(rbw, ['unlocked'], { env: { ...process.env, RBW_PROFILE: d.slice(4) } }).status === 0)
let app, fail = 0
srv.listen(0, '127.0.0.1', async () => {
  try {
    app = spawn('src-tauri/target/debug/vault-desktop.exe', { env: { ...process.env, VAULT_DESKTOP_DIR: path.join(dir, 'data'), WEBVIEW2_USER_DATA_FOLDER: path.join(dir, 'web'), VAULT_DESKTOP_RBW_PREFIX: prefix, VAULT_DESKTOP_RBW_SERVER: 'http://127.0.0.1:' + srv.address().port, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9335' } })
    let p
    for (let n = 0; n < 24 && !p; n++) { await new Promise((r) => setTimeout(r, 400)); try { const b = await chromium.connectOverCDP('http://127.0.0.1:9335'); const q = b.contexts()[0].pages()[0]; q.setDefaultTimeout(5000); await q.locator('h1').waitFor(); p = q } catch {} }
    const errs = []; p.on('pageerror', (e) => errs.push(e.message))
    const t = async (name, f) => { try { const x = await f(); console.log('ok   ' + name + (x ? `  [${x}]` : '')) } catch (e) { fail++; console.log('FAIL ' + name + '\n     ' + e.message.split('\n').slice(0, 5).join('\n     ')); await p.screenshot({ path: out + 'fail-' + fail + '.png' }) } }
    const has = (s) => p.getByText(s).first().waitFor(), eq = (a, b) => { if (a !== b) throw new Error(`got ${JSON.stringify(a)}, wanted ${JSON.stringify(b)}`) }
    const row = (n) => p.locator('#items [role=option]').filter({ has: p.getByText('Item ' + n, { exact: true }) }), box = (n) => row(n).getByRole('checkbox')
    const names = () => folders.map((f) => plain(f.name)).sort().join(), id = (name) => folders.find((f) => plain(f.name) === name)?.id, inside = (name) => ciphers.filter((x) => x.folderId === id(name)).length
    const place = (s) => p.locator(`[role=treeitem][title="${s}"]`), saved = async () => p.waitForFunction(() => !document.body.innerText.includes('Saving…'))
    const vault = () => p.getByRole('treeitem', { name: /^Mine/ })
    await t('sign in with an emailed new-device code', async () => {
      state.newDevice = true
      await p.getByRole('button', { name: 'Add account' }).last().click(); await p.getByLabel('Email').fill(EMAIL); await p.getByLabel('Name in the sidebar').fill('Mine'); await p.screenshot({ path: out + 'add.png' }); await p.locator('footer').getByRole('button', { name: 'Add account' }).click()
      await p.getByLabel('Master password').fill('wrong'); await p.keyboard.press('Enter'); await has(/incorrect/)
      await p.getByLabel('Master password').fill(PASS); await p.keyboard.press('Enter'); await p.getByLabel('Code from your email').fill('777777'); await p.keyboard.press('Enter'); await row(0).waitFor(); state.newDevice = false })
    await t('unlock speed', async () => { await p.waitForFunction(() => !document.querySelector('.spin')); await p.keyboard.press('Control+l'); await vault().click(); await p.getByLabel('Master password').fill(PASS); const t0 = Date.now(); await p.keyboard.press('Enter'); await row(0).waitFor(); return Date.now() - t0 + ' ms from Enter to items' })
    await t('checkboxes and shift-click select, then move by typing a folder name', async () => {
      await p.waitForFunction(() => !document.querySelector('.spin')); await row(0).hover(); await box(0).click(); await box(4).click({ modifiers: ['Shift'] }); await has('5 selected'); await p.screenshot({ path: out + 'select.png' })
      await p.keyboard.press('Control+m'); await p.keyboard.type('emp'); await has(/5 items will move to Empty/); await p.screenshot({ path: out + 'move.png' }); await p.keyboard.press('Enter'); await has('5 items moved to Empty'); eq(inside('Empty'), 5); await p.screenshot({ path: out + 'moved.png' }) })
    await t('undo puts them back where they were', async () => { await p.keyboard.press('Control+z'); await has(/Undone: 5 items/); eq(inside('Empty'), 0); eq(inside('Home/Network'), 150) })
    await t('select everything, move into a new folder, undo removes it', async () => {
      await vault().click(); await p.getByLabel(/^Search in/).fill('Item 1'); const n = await p.locator('#items [role=option]').count(); await p.getByRole('checkbox', { name: /^Select all/ }).click(); await has(n + ' selected'); await p.keyboard.press('Control+m')
      await p.getByLabel(/Or a new folder/).fill('Home/Garage'); seen.length = 0; const t0 = Date.now(); await p.keyboard.press('Enter'); await has(n + ' items moved to Garage'); const ms = Date.now() - t0; eq(inside('Home/Garage'), n); eq(seen.filter((x) => x.includes('move')).length, 1)
      await p.keyboard.press('Control+z'); await has('Undone'); eq(names(), 'Empty,Home,Home/Network'); eq(inside('Home/Network'), 150); return `${n} items in ${ms} ms` })
    await t('drag selected items onto a folder', async () => { await p.getByLabel('Clear search').click(); await box(6).click({ force: true }); await box(8).click(); await row(8).dragTo(place('Home')); await has('2 items moved to Home'); eq(inside('Home'), 2) })
    await t('create, rename and drag folders', async () => {
      await vault().click({ button: 'right' }); await p.getByRole('menuitem', { name: 'New folder' }).click(); await p.keyboard.type('Work'); await p.keyboard.press('Enter'); await has('Work created'); await saved(); eq(!!id('Work'), true)
      await place('Home').click({ button: 'right' }); await p.getByRole('menuitem', { name: 'Rename' }).click(); await p.keyboard.type('House'); await p.keyboard.press('Enter'); await p.getByRole('button', { name: 'Change 2 names' }).click(); await has('Home renamed to House'); eq(names(), 'Empty,House,House/Network,Work')
      await place('Empty').dragTo(place('Work')); await has('Empty moved to Work'); eq(names(), 'House,House/Network,Work,Work/Empty') })
    await t('deleting a folder keeps its items, and undo restores both', async () => {
      await place('House').first().getByRole('button').click(); await place('House/Network').click(); await place('House/Network').press('Delete'); await p.getByRole('button', { name: 'Delete folder' }).click(); await has('Network deleted'); eq(inside('House'), 152); eq(id('House/Network'), undefined)
      await p.keyboard.press('Escape'); await p.keyboard.press('Control+z'); await has('Undone: Network deleted'); eq(inside('House/Network'), 150) })
    await t('favorite, trash and restore', async () => { await vault().click(); await row(10).click(); await p.getByRole('button', { name: 'Favorite' }).click(); await has('Item 10 added to favorites'); await p.locator('#items').press('Delete'); await has('Item 10 moved to trash'); const x = ciphers.find((x) => plain(x.name) === 'Item 10'); eq(!!x.deletedDate && x.favorite, true); await p.keyboard.press('Control+z'); await has('Undone: Item 10'); eq(x.deletedDate, null) })
    await t('view-only collections are refused, and sharing asks first', async () => { await row('shared').click(); await p.keyboard.press('Control+m'); eq(await p.locator('dialog label', { hasText: 'Bills' }).locator('input').isDisabled(), true); await p.keyboard.press('Escape'); await place('House').last().getByRole('button').click(); const x = ciphers[3].organizationId; await row(3).dragTo(place('House/Streaming')); await has(/will belong to Family/); eq(ciphers[3].organizationId, x); await p.getByRole('button', { name: 'Cancel' }).click() })
    await t('a failed save is put back and explained', async () => { const before = inside('Work'); await p.waitForTimeout(300); await vault().click(); state.offline = true; await row(20).click(); await p.keyboard.press('Control+m'); await p.keyboard.type('work'); await p.keyboard.press('Enter'); await has(/^Not saved/); const m = await p.getByText(/^Not saved/).first().innerText(); state.offline = false; eq(inside('Work'), before); if ((await row(20).innerText()).includes('Work')) throw new Error('still shown in Work'); return m })
    await t('window holds no hidden values, and folders can be found by search', async () => { if (/pw-\d/.test(await p.content())) throw new Error('secret in the page'); await p.keyboard.press('Control+k'); await p.keyboard.type('Item 7'); await has(/match/); await p.keyboard.press('Escape') })
    await t('closing the app locks the vault behind it', async () => { eq(agentUp(), true); await p.getByRole('button', { name: 'Settings' }).click(); await p.locator('dialog nav').getByRole('button', { name: 'Startup and updates' }).click(); await p.getByLabel('Keep running in the tray when closed').uncheck(); await p.keyboard.press('Escape'); const gone = new Promise((r) => app.on('exit', r)); await p.getByRole('button', { name: 'Close window' }).click().catch(() => {}); await gone; eq(agentUp(), false) })
    console.log(errs.length ? 'page errors: ' + errs.join(' | ') : 'no page errors')
  } catch (e) { fail++; console.log('FAIL', e.message) }
  if (app.exitCode === null) { const g = new Promise((r) => app.on('exit', r)); app.kill(); await g }
  for (const d of profiles()) { spawnSync(rbw, ['stop-agent'], { env: { ...process.env, RBW_PROFILE: d.slice(4) } }); for (const r of [process.env.LOCALAPPDATA, process.env.APPDATA]) fs.rmSync(path.join(r, d), { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }) }
  await new Promise((r) => setTimeout(r, 600)); fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 })
  console.log(fail + ' failed'); process.exit(fail ? 1 : 0)
})
