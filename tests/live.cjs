// Drives the debug .exe against tests/fake-bw.cjs, in a throwaway folder. Usage: node tests/live.cjs [playwright module path]
// Build first: pnpm tauri build --debug --no-bundle
const { chromium } = require(process.argv[2] || 'playwright')
const { spawn, spawnSync } = require('child_process'), fs = require('fs'), os = require('os'), path = require('path')
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vault-desktop-live-')), out = '.impeccable/review/live-'
let app
const start = async () => {
  app = spawn('src-tauri/target/debug/vault-desktop.exe', { env: { ...process.env, VAULT_DESKTOP_DIR: path.join(dir, 'data'), WEBVIEW2_USER_DATA_FOLDER: path.join(dir, 'web'), VAULT_DESKTOP_FAKE_BW: path.resolve('tests/fake-bw.cjs'), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9334' } })
  for (let n = 0; n < 24; n++) { await new Promise((r) => setTimeout(r, 400)); try { const b = await chromium.connectOverCDP('http://127.0.0.1:9334'); const p = b.contexts()[0].pages()[0]; p.setDefaultTimeout(6000); await p.locator('h1').waitFor(); return p } catch {} }
  throw new Error('window did not open')
}
const stop = async () => { const gone = new Promise((r) => app.on('exit', r)); app.kill(); await gone; await new Promise((r) => setTimeout(r, 800)) }
let fail = 0
;(async () => {
  let p = await start()
  const errs = []; p.on('pageerror', (e) => errs.push(e.message))
  const t = async (name, f) => { try { await f(); console.log('ok   ' + name) } catch (e) { fail++; console.log('FAIL ' + name + '\n     ' + e.message.split('\n').slice(0, 5).join('\n     ')); await p.screenshot({ path: out + 'fail-' + fail + '.png' }) } }
  const has = (s) => p.getByText(s).first().waitFor()
  const h1 = async (s) => { await p.locator('h1', { hasText: s }).waitFor() }
  const eq = (a, b) => { if (a !== b) throw new Error(`got ${a}, wanted ${b}`) }
  const add = async (email, name) => { await p.getByRole('button', { name: 'Add account' }).last().click(); await p.getByLabel('Email').fill(email); await p.getByLabel('Name in the sidebar').fill(name); await p.getByLabel('Open it with').selectOption('bw'); await p.locator('footer').getByRole('button', { name: 'Add account' }).click(); await h1('Unlock ' + name) }
  const pw = async (s) => { await p.getByLabel('Master password').fill(s); await p.keyboard.press('Enter') }
  await t('starts empty', async () => { await h1('Add your first account'); await p.screenshot({ path: out + 'first.png' }) })
  await t('the title bar drags the window everywhere but its buttons', async () => {
    const r = await p.evaluate(() => { const h = document.querySelector('header.shell').getBoundingClientRect(), s = document.querySelector('header .search').getBoundingClientRect(), dead = []; let right = 0
      for (let x = h.left + 2; x < h.right - 2; x += 3) for (const y of [h.top + 3, h.top + h.height / 2, h.bottom - 3]) { const e = document.elementFromPoint(x, y); if (e.closest('button')) continue; if (!e.hasAttribute('data-tauri-drag-region')) dead.push(`${Math.round(x)},${Math.round(y)} ${e.className}`); else if (x > s.right && y === h.top + h.height / 2) right++ }
      return { dead: dead.slice(0, 5).join(' | '), right } })
    eq(r.dead, ''); if (r.right < 10) throw new Error('no room to drag right of the search bar: ' + r.right)
  })
  await t('new device: wrong password, then code', async () => {
    await add('device@example.com', 'Home vault'); await pw('nope'); await has(/Invalid master password/); eq(await p.getByLabel('Master password').inputValue(), '')
    await pw('demo-pass'); await p.getByLabel('Code from your email').waitFor(); await p.screenshot({ path: out + 'code.png' }); await p.keyboard.type('123456'); await p.keyboard.press('Enter'); await p.locator('#items').getByText('Main router').waitFor()
  })
  await t('folders and shared collections show as trees', async () => { await p.locator('[role=treeitem][title="Home"]').getByRole('button').click(); await p.locator('[role=treeitem][title="Home/Network"]').click(); await h1('Network'); eq(await p.locator('#items [role=option]').count(), 2); await has('Test Family') })
  await t('window holds no hidden values until shown', async () => {
    await p.locator('#items').getByText('Main router').click(); await p.getByRole('article').getByText(/^\d{3} \d{3}$/).waitFor()
    if ((await p.content()).includes('fake-secret')) throw new Error('secret in the page')
    await p.getByRole('button', { name: 'Show password' }).click(); await p.waitForFunction(() => document.querySelector('article').innerText.includes('fake-secret-1')); await p.screenshot({ path: out + 'item.png' })
    // a refresh in the background must not hide it
    await p.getByRole('button', { name: 'Sync all vaults' }).click(); await has(/1 vault synced/); if (!(await p.locator('article').innerText()).includes('fake-secret-1')) throw new Error('hidden by a sync')
    await p.getByRole('button', { name: 'Hide password' }).click(); if ((await p.content()).includes('fake-secret')) throw new Error('still in the page after hiding')
  })
  await t('copies a password without the window seeing it', async () => { await p.keyboard.press('Control+p'); await has('Main router: password copied. Clears in 30 s.'); // Read it from outside the app, and never print it: it could be something the user just copied.
    const real = spawnSync('pwsh', ['-NoProfile', '-Command', 'Get-Clipboard -Raw'], { encoding: 'utf8' }).stdout.trim()
    if (real !== 'fake-secret-1') throw new Error(`Windows clipboard does not match (length ${real.length})`) })
  await t('nothing can be changed through bw', async () => {
    eq(await p.getByRole('button', { name: /New item|Edit|Move to folder|Move to trash|New folder/ }).count(), 0)
    await p.keyboard.press('Control+n'); await has(/read-only through bw/); await p.locator('#items').getByText('Main router').click(); await p.keyboard.press('Delete'); await has(/read-only through bw/); await p.keyboard.press('Control+m'); eq(await p.locator('dialog').count(), 0); eq(await p.getByRole('checkbox', { name: /^Select/ }).count(), 0); await p.keyboard.press('Control+e'); eq(await p.locator('#ed-name').count(), 0); eq(await p.locator('#items [role=option]').count(), 2)
    await p.locator('[role=treeitem][title="Home/Network"]').click({ button: 'right' }); eq(await p.getByRole('menuitem', { name: 'Rename' }).isDisabled(), true); await p.keyboard.press('Escape')
  })
  await t('second account with two-step login, search spans both', async () => {
    await add('two@example.com', 'Work vault'); await pw('demo-pass'); await p.getByLabel('Two-step login with').waitFor(); await p.getByRole('button', { name: 'Continue' }).click(); await p.getByLabel('Two-step login code').fill('123456'); await p.keyboard.press('Enter'); await p.locator('#items').getByText('Main router').waitFor()
    await p.keyboard.press('Control+k'); await p.keyboard.type('router'); await has('2 matches'); await p.keyboard.press('Escape')
  })
  await t('re-prompt items stay closed', async () => { await p.getByRole('treeitem', { name: /^Home vault/ }).click(); await p.locator('#items').getByText('Bank').click(); await has(/asks for your master password again/); await p.keyboard.press('Control+p'); await has(/Switch this vault to rbw in Settings to open it here/) })
  await t('sync works', async () => { await p.waitForFunction(() => !document.querySelector('.spin')).catch(() => {}); await p.getByRole('button', { name: 'Sync all vaults' }).click(); await has('2 vaults synced') })
  await t('locking inside a collection empties the window', async () => {
    await p.locator('[role=treeitem][title="House/Streaming"], [role=treeitem][title="House"]').first().click(); await p.keyboard.press('Control+l'); await h1('Unlock Home vault')
    if (/Main router|Porch camera|Test Family/.test(await p.evaluate(() => document.body.innerText))) throw new Error('vault contents still shown')
  })
  await t('accounts survive a restart, locked, and need no code', async () => { await stop(); p = await start(); await h1('All vaults are locked'); await p.getByRole('button', { name: 'Unlock Home vault' }).click(); await pw('demo-pass'); await p.locator('#items').getByText('Main router').waitFor() })
  await t('signing out removes the account folder', async () => { const n = fs.readdirSync(path.join(dir, 'data', 'accounts')).length; await p.getByRole('treeitem', { name: /^Home vault/ }).click({ button: 'right' }); await p.getByRole('menuitem', { name: 'Sign out of this vault' }).click(); await has('Home vault signed out'); eq(fs.readdirSync(path.join(dir, 'data', 'accounts')).length, n - 1) })
  const logs = fs.readdirSync(path.join(dir, 'data', 'accounts')).map((d) => fs.readFileSync(path.join(dir, 'data', 'accounts', d, 'log.txt'), 'utf8')).join('')
  await t('no secret was ever a command argument', async () => { if (/demo-pass|session-|fake-secret/.test(logs)) throw new Error('found one') })
  console.log(errs.length ? 'page errors: ' + errs.join(' | ') : 'no page errors'); console.log(fail + ' failed')
})().catch((e) => { fail++; console.log('FAIL', e.message) }).finally(async () => { await stop().catch(() => {}); fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); process.exit(fail ? 1 : 0) })
