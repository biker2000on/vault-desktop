// Filling logins from the browser extension: the debug .exe, the real helper and extension, and a test Chromium.
// The extension gets a right to all websites here, because nobody clicks its button. Usage: node tests/live-browser.cjs [playwright]
const { chromium } = require(process.argv[2] || 'playwright')
const { spawn, spawnSync } = require('child_process'), http = require('http'), fs = require('fs'), os = require('os'), path = require('path')
const make = require('../../rbw-windows/tests/server.cjs'), A = make(6, false, 'sam@example.com')
const srv = http.createServer((q, r) => { q.url = q.url.replace(/^\/[^/]+/, ''); A.srv.emit('request', q, r) })
const get = (n) => A.ciphers.find((x) => A.open(x).name === n)
const uri = (n, u, match = null) => { const x = get(n); x.login.uris = [{ uri: A.seal(x, u), match }] }
uri('Item 1', 'http://site1.example'); uri('Item 2', 'http://login.site1.example'); get('Item 2').login.totp = A.seal(get('Item 2'), 'JBSWY3DPEHPK3PXP'); uri('Item asks', 'http://site1.example'); uri('Item 4', 'http://site1.example', 5); uri('Item 5', 'http://site1.example:9', 1)
const PAGES = {
  '/login': '<form><input name=q type=search><input name=user autocomplete=username><input name=pw type=password><button>Go</button></form><iframe src="http://evil.example/login" width=400 height=200></iframe>',
  '/name': '<form><input id=email type=email placeholder="Email"><button>Next</button></form>', '/new': '<form><input name=user autocomplete=username><input type=password name=new autocomplete=new-password><input type=password name=confirm autocomplete=new-password></form>',
  '/code': '<form><input name=otp autocomplete=one-time-code></form>', '/hidden': '<form><input name=user><input type=password style="opacity:0"></form>', '/none': '<p>Nothing here</p>',
  '/react': '<form><input name=email type=email><input type=password name=password></form><script>window.seen=[];document.querySelectorAll("input").forEach(i=>{const d=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value");Object.defineProperty(i,"value",{get(){return d.get.call(this)},set(v){window.trap=1;d.set.call(this,v)}});i.addEventListener("input",()=>window.seen.push(d.get.call(i)))})</script>',
}
const site = http.createServer((q, r) => { r.writeHead(200, { 'Content-Type': 'text/html' }); r.end('<!doctype html><title>t</title>' + (PAGES[q.url] ?? '')) })
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vault-desktop-browser-')), out = '.impeccable/review/browser-', prefix = `vdbrow${process.pid}-`, rbw = path.resolve('src-tauri/target/debug/rbw/rbw.exe'), hive = `Software\\VaultDesktopTest${process.pid}`
const steered = path.join(dir, 'steered'), hello = path.join(dir, 'hello'), reg = (...a) => spawnSync('reg', a, { encoding: 'utf8' }), HOST = 'com.vaultdesktop.fill'
const env = { ...process.env, VAULT_DESKTOP_PIPE: `vdbrow${process.pid}` }, mine = []
let app, ctx, fail = 0
site.listen(0, '127.0.0.1', () => srv.listen(0, '127.0.0.1', async () => {
  try {
    fs.writeFileSync(steered, '1'); fs.writeFileSync(hello, 'yes')
    app = spawn('src-tauri/target/debug/vault-desktop.exe', { env: { ...env, VAULT_DESKTOP_DIR: path.join(dir, 'data'), WEBVIEW2_USER_DATA_FOLDER: path.join(dir, 'web'), VAULT_DESKTOP_RBW_PREFIX: prefix, VAULT_DESKTOP_REGISTRY: hive, VAULT_DESKTOP_STEERED: steered, VAULT_DESKTOP_HELLO: hello, VAULT_DESKTOP_RBW_SERVER: `http://127.0.0.1:${srv.address().port}/{email}`, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9342' } })
    let p
    for (let n = 0; n < 24 && !p; n++) { await new Promise((r) => setTimeout(r, 400)); try { const b = await chromium.connectOverCDP('http://127.0.0.1:9342'); const q = b.contexts()[0].pages()[0]; q.setDefaultTimeout(4000); await q.locator('h1').waitFor(); p = q } catch {} }
    const t = async (name, f) => { try { const x = await f(); console.log('ok   ' + name + (x ? `  [${x}]` : '')) } catch (e) { fail++; console.log('FAIL ' + name + '\n     ' + e.message.split('\n').slice(0, 5).join('\n     ')); await p.screenshot({ path: out + 'fail-' + fail + '.png' }) } }
    const has = (s) => p.getByText(s).first().waitFor(), eq = (a, b) => { const [x, y] = [a, b].map((v) => JSON.stringify(v)); if (x !== y) throw new Error(`got ${x}, wanted ${y}`) }, btn = (n) => p.getByRole('button', { name: n, exact: true })
    await p.getByRole('button', { name: 'Add account' }).last().click(); await p.getByLabel('Email').fill(A.EMAIL); await p.getByLabel('Name in the sidebar').fill('Mine'); await p.locator('footer').getByRole('button', { name: 'Add account' }).click(); await p.getByLabel('Master password').fill(A.PASS); await p.keyboard.press('Enter'); await has('Item 0')

    let sw, ext
    await t('turning it on saves the extension and tells the browsers', async () => {
      await p.getByRole('button', { name: 'Settings' }).first().click(); await p.locator('.set', { hasText: 'Browser filling' }).getByRole('button').click(); await btn('Turn on').click(); await has('Load unpacked'); await p.screenshot({ path: out + 'setup.png' })
      const v = reg('query', `HKCU\\${hive}\\Software\\Google\\Chrome\\NativeMessagingHosts\\${HOST}`, '/ve').stdout.match(/REG_SZ\s+(.+)/)[1].trim(), h = JSON.parse(fs.readFileSync(v, 'utf8')); eq([h.name, h.type, fs.existsSync(h.path)], [HOST, 'stdio', true])
      // only test browsers look here
      for (const b of ['Chromium', 'Google\\Chrome for Testing']) { const k = `HKCU\\Software\\${b}\\NativeMessagingHosts\\${HOST}`; if (reg('query', k).status === 0) throw new Error('already there: ' + k); reg('add', k, '/ve', '/d', v, '/f'); mine.push(k) }
      ext = path.join(dir, 'ext'); fs.cpSync(path.join(path.dirname(v), 'browser-extension'), ext, { recursive: true }); const m = JSON.parse(fs.readFileSync(path.join(ext, 'manifest.json'))); eq(m.permissions, ['activeTab', 'scripting', 'storage', 'nativeMessaging']); m.host_permissions = ['<all_urls>']; fs.writeFileSync(path.join(ext, 'manifest.json'), JSON.stringify(m)) })
    ctx = await chromium.launchPersistentContext(path.join(dir, 'chrome'), { channel: 'chromium', headless: true, env, args: [`--disable-extensions-except=${ext}`, `--load-extension=${ext}`, `--host-resolver-rules=MAP *.example 127.0.0.1:${site.address().port}`] })
    sw = ctx.serviceWorkers()[0] ?? await ctx.waitForEvent('serviceworker', { timeout: 8000 })
    const w = ctx.pages()[0], ask = async (m) => { await w.bringToFront(); return sw.evaluate((m) => actions[m.do](m), m) }, at = (u) => w.goto('http://' + u)
    // the popup's own page, with its messages carried by hand because it sits in a tab here
    const pop = async () => { const q = await ctx.newPage(); await q.exposeFunction('carry', ask); await q.addInitScript(() => { chrome.runtime.sendMessage = (m) => window.carry(m) }); await q.setViewportSize({ width: 340, height: 260 }); await q.goto(sw.url().replace('worker.js', 'popup.html')); return q }
    const vals = (f = w) => f.locator('input').evaluateAll((l) => l.map((i) => i.value))

    await t('an unknown browser gets nothing', async () => { await at('site1.example/login'); eq(await ask({ do: 'list' }), { need: 'connect' }); eq(await ask({ do: 'get', ref: 'x:y' }), { need: 'connect' }) })
    await t('connecting asks in the app; deny, a failed Hello, then yes', async () => {
      let r = ask({ do: 'connect' }); await has('Connect Chrome to your vaults?'); await p.screenshot({ path: out + 'connect.png' }); await btn('Deny').click(); if (!(await r).error) throw new Error('no error')
      fs.writeFileSync(hello, 'no'); r = ask({ do: 'connect' }); await has('Connect Chrome to your vaults?'); await btn('Connect').click(); eq((await r).error, 'This was not confirmed with Windows Hello.')
      fs.writeFileSync(hello, 'yes'); const q = await pop(); await q.getByText('Connect this browser once.').waitFor(); await q.screenshot({ path: out + 'popup-connect.png' }); await q.getByRole('button', { name: 'Connect' }).click(); await has('Connect Chrome to your vaults?'); await btn('Connect').click(); await q.locator('.fill').first().waitFor(); await q.screenshot({ path: out + 'popup-list.png' }); await q.close()
      const { token } = await sw.evaluate(() => chrome.storage.local.get('token')); if (fs.readdirSync(path.join(dir, 'data'), { recursive: true }).some((f) => { const x = path.join(dir, 'data', f); return fs.statSync(x).isFile() && fs.readFileSync(x).includes(token) })) throw new Error('the token is on disk') })
    let refs = {}
    await t('only logins for this website are offered', async () => { const r = await ask({ do: 'list' }); refs = Object.fromEntries(r.items.map((i) => [i.name, i.ref])); eq(r.items.map((i) => [i.name, i.username, i.closed, i.code]), [['Item 1', 'user1', false, false], ['Item 2', 'user2', false, true], ['Item asks', 'userasks', true, false]]); eq(JSON.stringify(r).includes('pw-'), false); await at('site3.example/login'); eq((await ask({ do: 'list' })).items, []) })
    await t('a login for https is not offered on http, or for another website', async () => { eq((await ask({ do: 'get', ref: refs['Item 1'] })).error, "That login isn't saved for this website."); await at('site1.example.evil.example/login'); eq((await ask({ do: 'list' })).items, []) })
    await t('fills username and password, not the frame of another website', async () => { await at('site1.example/login'); eq(await ask({ do: 'fill', ref: refs['Item 1'] }), { filled: ['username', 'password'] }); eq(await vals(), ['', 'user1', 'pw-1-é']); eq(await vals(w.frames()[1]), ['', '', '']) })
    await t('fills through the popup with Enter', async () => { await at('site1.example/login'); const q = await pop(); await q.locator('.fill').first().waitFor(); await q.evaluate(() => { window.close = () => (window.done = true) }); await q.locator('.fill').first().press('Enter'); await q.waitForFunction(() => window.done); eq(await vals(), ['', 'user1', 'pw-1-é']); await q.close() })
    await t('username first, code later, and framework fields', async () => { await at('site1.example/name'); eq(await ask({ do: 'fill', ref: refs['Item 2'] }), { filled: ['username'] }); await at('site1.example/code'); eq(await ask({ do: 'fill', ref: refs['Item 2'] }), { filled: ['code'] }); if (!/^\d{6}$/.test((await vals())[0])) throw new Error('no code'); await at('site1.example/react'); await ask({ do: 'fill', ref: refs['Item 1'] }); eq(await w.evaluate(() => [window.seen, window.trap ?? 0]), [['user1', 'pw-1-é'], 0]) })
    await t('leaves new-password and unseen fields alone', async () => { await at('site1.example/new'); await ask({ do: 'fill', ref: refs['Item 1'] }); eq((await vals()).slice(1), ['', '']); await at('site1.example/hidden'); await ask({ do: 'fill', ref: refs['Item 1'] }); eq((await vals())[1], ''); await at('site1.example/none'); eq(await ask({ do: 'fill', ref: refs['Item 1'] }), { filled: [] }) })
    await t('an item that asks for the master password stays shut', async () => { eq((await ask({ do: 'get', ref: refs['Item asks'] })).error, 'This login asks for your master password again. Open it in Vault Desktop.') })
    await t('a browser that is remotely controlled is refused', async () => { fs.rmSync(steered); try { eq((await ask({ do: 'list' })).error, 'Another program controls this browser, so nothing is filled here.') } finally { fs.writeFileSync(steered, '1') } })
    await t('another program can not ask', async () => { const say = (o) => { const b = Buffer.from(JSON.stringify(o)), n = Buffer.alloc(4); n.writeUInt32LE(b.length); return Buffer.concat([n, b]) }, id = fs.readFileSync('browser-extension/id.txt', 'utf8').trim(), run = (exe) => JSON.parse(spawnSync(exe, [`chrome-extension://${id}/`], { env, input: say({ do: 'connect' }), timeout: 5000 }).stdout.subarray(4)).error; eq(run(path.resolve('agent-cli/target/debug/vault-agent.exe')), 'Only a browser can ask for this.'); const copy = path.join(dir, 'vault-agent.exe'); fs.copyFileSync('agent-cli/target/debug/vault-agent.exe', copy); eq(run(copy), 'Vault Desktop closed the connection.') })
    await t('a locked vault offers nothing and says so', async () => { await p.keyboard.press('Escape'); await p.getByRole('button', { name: /^Lock/ }).first().click(); await p.getByLabel('Master password').waitFor(); await at('site1.example/login'); eq(await ask({ do: 'list' }), { items: [], locked: ['Mine'], site: 'site1.example' }); const q = await pop(); await q.getByText('Mine is locked.').waitFor(); await q.screenshot({ path: out + 'popup-locked.png' }); await q.close() })
    await t('disconnecting ends it at once, turning off removes the keys', async () => { await p.getByRole('button', { name: 'Settings' }).first().click(); await p.locator('.set', { hasText: 'Browser filling' }).getByRole('button').click(); await btn('Disconnect Chrome').click(); await has('No browser is connected yet.'); eq(await ask({ do: 'list' }), { need: 'connect' }); await btn('Turn off').click(); await btn('Turn on').waitFor(); eq((await ask({ do: 'list' })).need !== undefined, true); eq(reg('query', `HKCU\\${hive}\\Software\\Google\\Chrome\\NativeMessagingHosts\\${HOST}`).status, 1) })
  } catch (e) { fail++; console.log('FAIL', e.message) }
  await ctx?.close().catch(() => {})
  for (const k of mine) reg('delete', k, '/f')
  if (app.exitCode === null) { const g = new Promise((r) => app.on('exit', r)); app.kill(); await g }
  for (const d of fs.readdirSync(process.env.LOCALAPPDATA).filter((d) => d.startsWith('rbw-' + prefix))) { spawnSync(rbw, ['stop-agent'], { env: { ...process.env, RBW_PROFILE: d.slice(4) } }); for (const r of [process.env.LOCALAPPDATA, process.env.APPDATA]) fs.rmSync(path.join(r, d), { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }) }
  reg('delete', `HKCU\\${hive}`, '/f')
  await new Promise((r) => setTimeout(r, 600)); fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 })
  console.log(fail + ' failed'); process.exit(fail ? 1 : 0)
}))
