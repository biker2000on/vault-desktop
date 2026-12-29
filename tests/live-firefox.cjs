// The extension in the real Firefox, with a throwaway profile and made-up logins. Usage: node tests/live-firefox.cjs [playwright]
const { chromium } = require(process.argv[2] || 'playwright')
const { spawn, spawnSync } = require('child_process'), http = require('http'), fs = require('fs'), os = require('os'), path = require('path')
const make = require('../../rbw-windows/tests/server.cjs'), A = make(3, false, 'sam@example.com')
const srv = http.createServer((q, r) => { q.url = q.url.replace(/^\/[^/]+/, ''); A.srv.emit('request', q, r) })
const site = http.createServer((q, r) => { r.writeHead(200, { 'Content-Type': 'text/html' }); r.end('<!doctype html><title>t</title><form><input name=user autocomplete=username><input name=pw type=password><button>Go</button></form>') })
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vault-desktop-fox-')), prefix = `vdfox${process.pid}-`, rbw = path.resolve('src-tauri/target/debug/rbw/rbw.exe'), hive = `Software\\VaultDesktopTest${process.pid}`, HOST = 'com.vaultdesktop.fill', KEY = `HKCU\\Software\\Mozilla\\NativeMessagingHosts\\${HOST}`
const reg = (...a) => spawnSync('reg', a, { encoding: 'utf8' }), steered = path.join(dir, 'steered'), hello = path.join(dir, 'hello'), env = { ...process.env, VAULT_DESKTOP_PIPE: `vdfox${process.pid}` }, uuid = '3f1c7f0e-5a0e-4d0c-9b7e-2f6d1c0a9e11'
process.on('unhandledRejection', (e) => { fail++; console.log('FAIL (late) ' + e.message) })
let app, fox, mine = false, fail = 0
site.listen(0, '127.0.0.1', () => srv.listen(0, '127.0.0.1', async () => {
  try {
    const web = `http://127.0.0.1:${site.address().port}`
    get('Item 1').login.uris = [{ uri: A.seal(get('Item 1'), web), match: null }]
    fs.writeFileSync(steered, '1'); fs.writeFileSync(hello, 'yes')
    app = spawn('src-tauri/target/debug/vault-desktop.exe', { env: { ...env, VAULT_DESKTOP_DIR: path.join(dir, 'data'), WEBVIEW2_USER_DATA_FOLDER: path.join(dir, 'web'), VAULT_DESKTOP_RBW_PREFIX: prefix, VAULT_DESKTOP_REGISTRY: hive, VAULT_DESKTOP_STEERED: steered, VAULT_DESKTOP_HELLO: hello, VAULT_DESKTOP_NET: 'http://127.0.0.1:9', VAULT_DESKTOP_RBW_SERVER: `http://127.0.0.1:${srv.address().port}/{email}`, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9344' } })
    let p
    for (let n = 0; n < 24 && !p; n++) { await new Promise((r) => setTimeout(r, 400)); try { const b = await chromium.connectOverCDP('http://127.0.0.1:9344'); for (const q of b.contexts()[0].pages()) if (await q.locator('h1').count()) { q.setDefaultTimeout(5000); p = q } } catch {} }
    const t = async (name, f) => { try { const x = await f(); console.log('ok   ' + name + (x ? `  [${x}]` : '')) } catch (e) { fail++; console.log('FAIL ' + name + '\n     ' + e.message.split('\n').slice(0, 5).join('\n     ')) } }
    const eq = (a, b) => { const [x, y] = [a, b].map((v) => JSON.stringify(v)); if (x !== y) throw new Error(`got ${x}, wanted ${y}`) }, btn = (n) => p.getByRole('button', { name: n, exact: true })
    await p.getByRole('button', { name: 'Add account' }).last().click(); await p.getByLabel('Email').fill(A.EMAIL); await p.getByLabel('Name in the sidebar').fill('Mine'); await p.locator('footer').getByRole('button', { name: 'Add account' }).click(); await p.getByLabel('Master password').fill(A.PASS); await p.keyboard.press('Enter'); await p.getByText('Item 0').first().waitFor()
    await p.getByRole('button', { name: 'Settings' }).first().click(); await p.locator('dialog nav').getByRole('button', { name: 'Browser filling' }).click(); await btn('Turn on').click(); await p.locator('dialog select').selectOption({ label: 'Firefox' }); await p.getByText('Load Temporary Add-on').waitFor(); await p.screenshot({ path: '.impeccable/review/firefox-setup.png' })
    const host = reg('query', `HKCU\\${hive}\\${KEY.slice(5)}`, '/ve').stdout.match(/REG_SZ\s+(.+)/)[1].trim()
    if (reg('query', KEY).status === 0) throw new Error('already there: ' + KEY)
    reg('add', KEY, '/ve', '/d', host, '/f'); mine = true
    const ext = path.join(dir, 'ext'), prof = path.join(dir, 'profile'); fs.cpSync(path.join(path.dirname(host), 'browser-extension-firefox'), ext, { recursive: true }); fs.mkdirSync(prof)
    const m = JSON.parse(fs.readFileSync(path.join(ext, 'manifest.json'))); m.host_permissions = ['<all_urls>']; fs.writeFileSync(path.join(ext, 'manifest.json'), JSON.stringify(m)); fs.appendFileSync(path.join(ext, 'worker.js'), '\nglobalThis.actions = actions\n')
    fs.writeFileSync(path.join(prof, 'user.js'), `user_pref("extensions.webextensions.uuids", ${JSON.stringify(JSON.stringify({ [m.browser_specific_settings.gecko.id]: uuid }))});user_pref("browser.shell.checkDefaultBrowser", false);user_pref("datareporting.policy.dataSubmissionEnabled", false);user_pref("app.update.enabled", false);`)
    fox = spawn('C:/Program Files/Mozilla Firefox/firefox.exe', ['--headless', '--no-remote', '--profile', prof, '--remote-debugging-port=9345', '--remote-allow-system-access'], { env: { ...env, MOZ_REMOTE_ALLOW_SYSTEM_ACCESS: '1' } })
    let ws; for (let n = 0; n < 40 && !ws; n++) { await new Promise((r) => setTimeout(r, 400)); ws = await new Promise((r) => { const w = new WebSocket('ws://127.0.0.1:9345/session'); w.onopen = () => r(w); w.onerror = () => r(null) }) }
    if (!ws) throw new Error('Firefox did not start')
    let id = 0; const wait = {}; ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.id) { m.type === 'error' ? wait[m.id][1](new Error(m.error + ': ' + m.message)) : wait[m.id][0](m.result) } }
    const bidi = (method, params = {}) => new Promise((a, b) => { wait[++id] = [a, b]; ws.send(JSON.stringify({ id, method, params })); setTimeout(() => b(new Error(method + ' took too long')), 9000) })
    await bidi('session.new', { capabilities: {} })
    const run = async (context, js) => { const r = await bidi('script.evaluate', { expression: `(async () => JSON.stringify(await (${js})))()`, target: { context }, awaitPromise: true }); if (r.type === 'exception') throw new Error(r.exceptionDetails.text); return r.result.value === undefined ? undefined : JSON.parse(r.result.value) }
    let w, back
    await t('Firefox accepts the extension', async () => { await bidi('webExtension.install', { extensionData: { type: 'path', path: ext } }); w = (await bidi('browsingContext.getTree')).contexts[0].context; const top = (await bidi('browsingContext.getTree', { 'moz:scope': 'chrome' })).contexts[0].context
      await run(top, `(gBrowser.addTab('moz-extension://${uuid}/popup.html', { triggeringPrincipal: Services.scriptSecurityManager.getSystemPrincipal() }), 1)`)
      for (let n = 0; n < 20 && !back; n++) { await new Promise((r) => setTimeout(r, 200)); back = (await bidi('browsingContext.getTree')).contexts.find((c) => c.url.startsWith('moz-extension'))?.context } if (!back) throw new Error('no extension page') })
    const ask = async (msg) => { await bidi('browsingContext.activate', { context: w }); return run(back, `chrome.runtime.getBackgroundPage().then((b) => b.actions[${JSON.stringify(msg.do)}](${JSON.stringify(msg)}))`) }, at = () => bidi('browsingContext.navigate', { context: w, url: web, wait: 'complete' }), vals = () => run(w, `[...document.querySelectorAll('input')].map((i) => i.value)`)
    await t('it gets nothing before it is connected', async () => { await at(); eq(await ask({ do: 'list' }), { need: 'connect' }) })
    await t('connecting asks in the app', async () => { const r = ask({ do: 'connect' }); await p.getByText('Connect Firefox to your vaults?').waitFor(); await btn('Connect').click(); eq(await r, { ok: true }) })
    await t('lists and fills only the login for this website', async () => { const { items } = await ask({ do: 'list' }); eq(items.map((i) => i.name), ['Item 1']); eq(await ask({ do: 'fill', ref: items[0].ref }), { filled: ['username', 'password'] }); eq(await vals(), ['user1', 'pw-1-é']) })
    await t('saves a login typed on the page', async () => { await at(); await run(w, `(document.querySelector('[name=user]').value = 'newbie', document.querySelector('[name=pw]').value = 'typed-é', 1)`); const r = await ask({ do: 'typed' }); eq([r.state, r.username, r.vaults.map((v) => v.name)], ['new', 'newbie', ['Mine']]); eq(await ask({ do: 'save', username: 'newbie', acc: r.vaults[0].id }), { ok: true }); const x = A.ciphers.map((x) => A.open(x)).find((x) => x.login?.username === 'newbie'); eq([x.name, x.login.password], ['127.0.0.1', 'typed-é']); eq((await ask({ do: 'typed' })).state, 'same') })
    ws.close()
  } catch (e) { fail++; console.log('FAIL', e.message) }
  if (mine) reg('delete', KEY, '/f')
  if (fox && fox.exitCode === null) { const g = new Promise((r) => fox.on('exit', r)); spawnSync('taskkill', ['/PID', String(fox.pid), '/T', '/F']); await g }
  if (app.exitCode === null) { const g = new Promise((r) => app.on('exit', r)); app.kill(); await g }
  for (const d of fs.readdirSync(process.env.LOCALAPPDATA).filter((d) => d.startsWith('rbw-' + prefix))) { spawnSync(rbw, ['stop-agent'], { env: { ...process.env, RBW_PROFILE: d.slice(4) } }); for (const r of [process.env.LOCALAPPDATA, process.env.APPDATA]) fs.rmSync(path.join(r, d), { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }) }
  reg('delete', `HKCU\\${hive}`, '/f'); await new Promise((r) => setTimeout(r, 800)); try { fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }) } catch (e) { console.log('left behind: ' + dir) }
  console.log(fail + ' failed'); process.exit(fail ? 1 : 0)
}))
function get(n) { return A.ciphers.find((x) => A.open(x).name === n) }
