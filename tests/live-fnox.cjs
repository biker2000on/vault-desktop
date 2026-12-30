// Keys for fnox: the debug .exe, the real fnox, vault-agent and rbw, and a made-up vault. A person's fnox, an agent's
// fnox, an agent that asks us to run it, and moving a .env file.
// Usage: node tests/live-fnox.cjs <playwright module path> <folder with fnox.exe>
process.env.VAULT_DESKTOP_PIPE = String(process.pid) // apart from other suites
const { chromium } = require(process.argv[2])
delete process.env.CLAUDECODE // these play a person at a terminal, also when Claude runs them
const { spawn, spawnSync } = require('child_process'), http = require('http'), fs = require('fs'), os = require('os'), path = require('path')
const make = require('../../rbw-windows/tests/server.cjs'), A = make(4, true, 'sam@example.com')
const srv = http.createServer((q, r) => { q.url = q.url.replace(/^\/[^/]+/, ''); A.srv.emit('request', q, r) })
const dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), 'vault-desktop-fn-'))), out = '.impeccable/review/fnox-', prefix = `vdfn${process.pid}-`, rbw = path.resolve('src-tauri/target/debug/rbw/rbw.exe'), exe = path.resolve('agent-cli/target/debug/vault-agent.exe'), fnox = path.resolve(process.argv[3], 'fnox.exe')
const profiles = () => fs.readdirSync(process.env.LOCALAPPDATA).filter((d) => d.startsWith('rbw-' + prefix)), hello = path.join(dir, 'hello'), work = path.join(dir, 'my project'), conf = path.join(dir, 'conf'), claude = path.join(dir, 'claude.exe')
const KEY = 'old-pass', ENV = 'shop-Zq81-key', env = { ...process.env, FNOX_CONFIG_DIR: conf, FNOX_AUDIT_PATH: path.join(dir, 'audit.log'), PATH: path.dirname(fnox) + ';' + process.env.PATH }
delete env.FNOX_DAEMON
const seen = [], kids = []
const start = (file, args, opt = {}) => { const p = spawn(file, args, { cwd: work, env, ...opt }); kids.push(p); const x = { out: '', err: '' }; p.stdin.end(); p.stdout.on('data', (d) => (x.out += d)); p.stderr.on('data', (d) => (x.err += d)); return new Promise((ok) => p.on('close', (c) => { x.code = c; ok(x) })) }
/** What an agent gets to see is kept, to look for keys in it. */
const agent = async (args, cwd = work) => { const x = await start(exe, args, { cwd }); seen.push(x.out, x.err); return x }
/** A person's terminal: started by something that has since closed, so that nothing leads back to whoever runs this test. */
let nth = 0
const person = (args) => {
  const to = path.join(dir, `person${++nth}.json`), inner = `const r=require('child_process').spawnSync(${JSON.stringify(fnox)},${JSON.stringify(args)},{encoding:'utf8',input:'',windowsHide:true,timeout:45000});const f=require('fs');f.writeFileSync(${JSON.stringify(to + '.p')},JSON.stringify({out:r.stdout,err:r.stderr,code:r.status}));f.renameSync(${JSON.stringify(to + '.p')},${JSON.stringify(to)})`
  spawnSync(process.execPath, ['-e', `setTimeout(()=>process.exit(),150);require('child_process').spawn(process.execPath,['-e',${JSON.stringify('setTimeout(()=>{' + inner + '},500)')}],{detached:true,stdio:'ignore',windowsHide:true}).unref()`], { cwd: work, env })
  return new Promise((ok, no) => { const end = Date.now() + 50000, w = setInterval(() => { if (fs.existsSync(to)) { clearInterval(w); ok(JSON.parse(fs.readFileSync(to))) } else if (Date.now() > end) { clearInterval(w); no(new Error('fnox never finished')) } }, 100) })
}
const show = ['node', '-p', "process.env.API + ' ' + (process.env.PLAIN || '') + ' ' + Buffer.from(process.env.API || '').toString('base64')"]
/** fnox draws its errors in a box. */
const flat = (s) => s.replace(/[│\s]+/g, ' ')
let app, fail = 0
srv.listen(0, '127.0.0.1', async () => {
  try {
    fs.writeFileSync(hello, 'yes'); fs.mkdirSync(work); fs.copyFileSync(process.execPath, claude)
    app = spawn('src-tauri/target/debug/vault-desktop.exe', { env: { ...env, VAULT_DESKTOP_DIR: path.join(dir, 'data'), WEBVIEW2_USER_DATA_FOLDER: path.join(dir, 'web'), VAULT_DESKTOP_RBW_PREFIX: prefix, VAULT_DESKTOP_RBW_SERVER: `http://127.0.0.1:${srv.address().port}/{email}`, VAULT_DESKTOP_HELLO: hello, VAULT_DESKTOP_HEADLESS: '1', WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9344' } })
    let p
    for (let n = 0; n < 24 && !p; n++) { await new Promise((r) => setTimeout(r, 400)); try { const b = await chromium.connectOverCDP('http://127.0.0.1:9344'); const q = b.contexts()[0].pages()[0]; q.setDefaultTimeout(6000); await q.locator('h1').waitFor(); p = q } catch {} }
    const errs = []; p.on('pageerror', (e) => errs.push(e.message))
    const t = async (name, f) => { try { await f(); console.log('ok   ' + name) } catch (e) { fail++; console.log('FAIL ' + name + '\n     ' + e.message.split('\n').slice(0, 6).join('\n     ')); await p.screenshot({ path: out + 'fail-' + fail + '.png' }); for (let n = 0; n < 3; n++) await p.keyboard.press('Escape') } }
    const eq = (a, b) => { const [x, y] = [a, b].map((v) => JSON.stringify(v)); if (x !== y) throw new Error(`got ${x}, wanted ${y}`) }, yes = (x, why) => { if (!x) throw new Error(why) }, btn = (name) => p.getByRole('button', { name, exact: true }), has = (s) => p.getByText(s).first().waitFor(), row = (n) => p.locator('#items [role=option]').filter({ has: p.getByText(n, { exact: true }) })
    const none = () => p.locator('dialog').waitFor({ state: 'detached' })
    const allow = async (how, shot) => { await btn('Allow once').waitFor({ timeout: 12000 }); if (shot) await p.screenshot({ path: out + shot + '.png' }); await btn(!how || how === 'Just this once' ? 'Allow once' : how).click(); await none() }
    const unlock = async () => { await p.locator('dialog').getByLabel('Master password').fill(A.PASS); await p.keyboard.press('Enter') }
    await p.getByRole('button', { name: 'Add account' }).last().click(); await p.getByLabel('Email').fill(A.EMAIL); await p.getByLabel('Name in the sidebar').fill('Mine'); await p.locator('footer').getByRole('button', { name: 'Add account' }).click(); await p.getByLabel('Master password').fill(A.PASS); await p.keyboard.press('Enter'); await row('Item 0').waitFor()
    await btn('Settings').click(); await p.locator('dialog nav').getByRole('button', { name: 'Agent access' }).click(); await btn('Turn on').click(); await has('Connect fnox'); await p.getByText('Connect fnox').scrollIntoViewIfNeeded(); await p.screenshot({ path: out + 'settings.png' }); await p.keyboard.press('Escape')
    await p.locator('[role=treeitem][title="Home"]').first().click({ button: 'right' }); await p.getByRole('menuitem', { name: 'Let agents use this' }).click(); await has(/Agents can ask/)
    const key = JSON.parse((await start(exe, ['find', 'keyed'])).out).items[0].item, ref = key.split(':')[1], other = A.ciphers.find((x) => A.open(x).name === 'Item 0').id
    const toml = (s) => fs.writeFileSync(path.join(work, 'fnox.toml'), s), PLAIN = 'PLAIN = { default = "hi", sensitive = false }\n', good = `[secrets]\nAPI = { provider = "vault-desktop", value = "${ref}/password", if_missing = "error" }\n${PLAIN}`

    await t('fnox-setup tells fnox where we are, and can be repeated', async () => {
      fs.mkdirSync(conf); fs.writeFileSync(path.join(conf, 'config.toml'), '[providers.mine]\ntype = "plain"\n'); fs.copyFileSync('agent-cli/provider.lua', 'agent-cli/target/debug/provider.lua')
      for (let n = 0; n < 2; n++) eq((await start(exe, ['fnox-setup'])).code, 0); const s = fs.readFileSync(path.join(conf, 'config.toml'), 'utf8'); eq([s.match(/vault-desktop\]/g).length, s.includes('daemon_cache = false'), s.includes('providers.mine')], [1, true, true])
      const x = await start(fnox, ['provider', 'test', 'vault-desktop']); eq([x.code, x.err.includes('error')], [0, false]) })
    await t('without a folder of its own, the setup lands where fnox looks', async () => {
      const bare = { ...env, XDG_CONFIG_HOME: path.join(dir, 'xdg') }; delete bare.FNOX_CONFIG_DIR; eq((await start(exe, ['fnox-setup'], { env: bare })).code, 0); eq((await start(fnox, ['provider', 'list'], { env: bare })).out.includes('vault-desktop'), true)
      const plain = { ...bare, USERPROFILE: path.join(dir, 'user') }; delete plain.XDG_CONFIG_HOME; eq((await start(exe, ['fnox-setup'], { env: plain })).code, 0); eq(fs.existsSync(path.join(dir, 'user', 'AppData', 'Local', 'fnox', 'config.toml')), true) })
    toml(good)
    await t('the question never scrolls sideways, however long the names', async () => {
      const r = agent(['fnox', '--', ...show, 'C:/' + 'long-folder-name/'.repeat(12)]); await btn('Allow once').waitFor({ timeout: 12000 })
      const at = (w) => p.evaluate((w) => { const d = document.querySelector('dialog'), b = d.querySelector('.body'); d.querySelector('dt').textContent = 'RADARR_API_KEY (imdb-import-lists) '.repeat(w); d.querySelector('dd').textContent = 'password, as A_RATHER_LONG_VARIABLE_NAME_FOR_A_KEY, Personal'; return [b.scrollWidth <= b.clientWidth, d.offsetWidth] }, w)
      eq(await at(1), [true, 760]); await p.screenshot({ path: out + 'wide.png' }); eq(await at(6), [true, 760]); await btn('Deny').click(); await r; await none() })
    await t('a person runs a command: asked with the exact command and folder, then it has the key', async () => {
      const r = person(['exec', '--no-redact', '--', ...show]); await has(/Let fnox use Item keyed\?/); const shown = await p.locator('dialog pre').innerText(); yes(shown.includes('exec --no-redact -- node -p') && shown.includes('in ' + work), 'shown: ' + shown); await allow('Until the vault locks', 'person'); const x = await r; eq([x.code, x.out.trim()], [0, `${KEY} hi ${Buffer.from(KEY).toString('base64')}`]) })
    await t('the same command is not asked about again, another one is', async () => {
      eq((await person(['exec', '--no-redact', '--', ...show])).code, 0); const r = person(['exec', '--', 'node', '-p', '1']); await btn('Deny').click({ timeout: 12000 }); const x = await r; yes(x.code !== 0 && /declined/.test(flat(x.err)), 'got ' + x.err); await none() })
    await t('printing a key warns, and can only be allowed once', async () => {
      for (let n = 0; n < 2; n++) { const r = person(['get', 'API']); await has(/straight to whoever ran it/); eq(await btn('Always').count(), 0); await allow('', 'print'); eq((await r).out.trim(), KEY) } })
    await t('an agent whose trail is lost is refused as well', async () => { env.CLAUDECODE = '1'; const r = person(['get', 'API']); delete env.CLAUDECODE; const x = await r; seen.push(x.out, x.err); yes(x.code !== 0 && /Agents can't use fnox directly/.test(flat(x.err)), 'got ' + x.err) })
    await t('an agent that runs fnox itself gets nothing, not even a question', async () => {
      for (const a of [['get', 'API'], ['exec', '--no-redact', '--', ...show], ['export']]) { const x = await start(claude, ['-e', `const r=require('child_process').spawnSync(${JSON.stringify(fnox)},${JSON.stringify(a)},{encoding:'utf8',input:''});console.log(r.stdout,r.stderr);process.exit(r.status)`]); seen.push(x.out, x.err); yes(x.code !== 0 && /Agents can't use fnox directly/.test(flat(x.out)), a[0] + ': ' + x.out); eq(await btn('Allow once').count(), 0) } })
    await t('nothing but fnox can ask', async () => { const x = await agent(['fnox-read', ref]); eq([x.code, /Only fnox/.test(x.err)], [1, true]) })
    await t('an agent asks us to run it: allowed first, output hidden', async () => {
      const r = agent(['fnox', '--', ...show]); await has(/use Item keyed\?/); yes((await p.locator('dialog').innerText()).includes('as API'), 'the variable is not shown'); await allow('Always', 'agent'); const x = await r; eq([x.code, x.out.trim()], [0, '[REDACTED] hi [hidden]']); const y = await agent(['fnox', '--', ...show]); eq([y.code, y.out.trim()], [0, x.out.trim()]) })
    await t('nothing starts before the yes', async () => { const r = agent(['fnox', '--', 'node', '-e', "require('fs').writeFileSync('ran','1')"]); await btn('Deny').click({ timeout: 12000 }); const x = await r; eq([x.code, fs.existsSync(path.join(work, 'ran'))], [1, false]); await none() })
    await t('the command an agent runs can get at the same keys only, and only hidden', async () => {
      const r = agent(['fnox', '--', 'cmd', '/c', 'fnox get API & fnox --if-missing error get MORE']); await allow(); await r
      const inner = agent(['run', '--env', 'T=' + key, '--', 'cmd', '/c', 'fnox get API']); await allow(); const x = await inner; yes(x.code !== 0 && /Agents can't use fnox directly/.test(flat(x.err)), 'got ' + x.err) })
    await t('a changed list of keys asks again, a key that is not shared is refused', async () => {
      toml(good + `PIN = { provider = "vault-desktop", value = "${ref}/PIN" }\n`); const r = agent(['fnox', '--', ...show]); await has('PIN'); await btn('Deny').click(); await r; await none()
      toml(good + `NOPE = { provider = "vault-desktop", value = "${other}" }\n`); const x = await agent(['fnox', '--', ...show]); eq([x.code, /No item shared with agents was found for NOPE/.test(x.err)], [1, true]); toml(PLAIN && '[secrets]\n' + PLAIN); eq(/take nothing from Vault Desktop/.test((await agent(['fnox', '--', ...show])).err), true); toml(good) })
    await t('a profile is passed on', async () => { toml(good + `[profiles.prod.secrets]\nAPI = { provider = "vault-desktop", value = "${ref}/PIN" }\n`); const r = agent(['fnox', '--profile', 'prod', '--', 'node', '-p', 'process.env.API.length']); await allow(); eq((await r).out.trim(), String('pin-secret'.length)); toml(good) })
    await t('a locked vault is opened first', async () => { await p.keyboard.press('Control+l'); await has('Unlock Mine'); const r = person(['exec', '--no-redact', '--', ...show]); await has(/wants to use a key from a vault/); await p.screenshot({ path: out + 'unlock.png' }); await unlock(); await allow(); eq((await r).code, 0) })
    await t('a .env file moves to fnox.toml, and stays as it is', async () => {
      const shop = path.join(dir, 'shop'), file = path.join(shop, '.env'), text = `SHOP_KEY="${ENV}"\r\nPORT=3000\r\n`; fs.mkdirSync(shop); fs.writeFileSync(file, text)
      const i = agent(['import', file]); await btn('Save 1 key').click({ timeout: 12000 }); const saved = JSON.parse((await i).out).saved[0].item; await none()
      const r = agent(['switch', file, 'SHOP_KEY=' + saved]); await btn('Save settings').waitFor(); await p.screenshot({ path: out + 'env.png' }); await btn('Save settings').click(); const x = JSON.parse((await r).out); await none()
      eq([x.keys, x.not_moved, fs.readFileSync(file, 'utf8') === text], [['SHOP_KEY'], ['PORT'], true]); const made = fs.readFileSync(path.join(shop, 'fnox.toml'), 'utf8'); yes(!made.includes(ENV) && !made.includes(saved.split(':')[0]), made)
      const g = agent(['fnox', '--', 'node', '-p', 'process.env.SHOP_KEY.length'], shop); await allow(); eq((await g).out.trim(), String(ENV.length)); eq(/already has SHOP_KEY/.test((await agent(['switch', file, 'SHOP_KEY=' + saved])).err), true) })
    await t('not asking: commands just run, printing a key is still asked, an agent\'s own fnox still gets nothing', async () => { await btn('Settings').click(); await p.locator('dialog nav').getByRole('button', { name: 'Agent access' }).click(); await p.getByLabel('How to ask about Home').selectOption('quiet'); await btn("Don't ask").click(); for (let n = 0; n < 50 && (await p.getByLabel('How to ask about Home').inputValue()) !== 'quiet'; n++) await p.waitForTimeout(100); eq(await p.getByLabel('How to ask about Home').inputValue(), 'quiet'); await p.keyboard.press('Escape'); await none()
      const x = await agent(['fnox', '--', 'node', '-p', '"n" + process.env.API.length']); eq([x.code, x.out.trim()], [0, 'n' + KEY.length]); eq((await person(['exec', '--no-redact', '--', 'node', '-p', 'process.env.API'])).out.trim(), KEY); const r = person(['get', 'API']); await has(/straight to whoever ran it/); await btn('Deny').click(); eq((await r).code === 0, false); await none()
      const y = await start(claude, ['-e', `const r=require('child_process').spawnSync(${JSON.stringify(fnox)},['exec','--no-redact','--','node','-p','process.env.API'],{encoding:'utf8',input:''});console.log(r.stdout,r.stderr);process.exit(r.status)`]); seen.push(y.out, y.err); yes(y.code !== 0 && /Agents can't use fnox directly/.test(flat(y.out)), y.out) })
    await t('an item\'s fnox reference is in its menu', async () => { await p.getByText('All vaults', { exact: true }).first().click(); await row('Item keyed').click({ button: 'right' }); await p.getByRole('menuitem', { name: 'Copy fnox reference' }).waitFor(); await p.keyboard.press('Escape') })
    await t('no key reached an agent or the disk', async () => { const all = seen.join('\n'); for (const s of [KEY, ENV, 'pin-secret', Buffer.from(KEY).toString('base64')]) if (all.includes(s)) throw new Error('agent saw ' + s)
      for (const f of [path.join(dir, 'data', 'agents.json'), path.join(dir, 'data', 'agents-log.json'), env.FNOX_AUDIT_PATH]) if (fs.existsSync(f)) for (const s of [KEY, ENV, 'pin-secret']) if (fs.readFileSync(f, 'utf8').includes(s)) throw new Error(f + ' has ' + s) })
    console.log(errs.length ? 'page errors: ' + errs.join(' | ') : 'no page errors')
  } catch (e) { fail++; console.log('FAIL', e.message) }
  for (const k of kids) if (k.exitCode === null) k.kill()
  if (app.exitCode === null) { const g = new Promise((r) => app.on('exit', r)); app.kill(); await g }
  for (const d of profiles()) { spawnSync(rbw, ['stop-agent'], { env: { ...process.env, RBW_PROFILE: d.slice(4) } }); for (const r of [process.env.LOCALAPPDATA, process.env.APPDATA]) fs.rmSync(path.join(r, d), { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }) }
  await new Promise((r) => setTimeout(r, 600)); try { fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }) } catch (e) { console.log('left behind, remove it by hand: ' + dir) }
  console.log(fail + ' failed'); process.exit(fail ? 1 : 0)
})
