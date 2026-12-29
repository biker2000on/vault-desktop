// A virtual machine that uses the vault on this PC: the debug .exe, vault-agent as it runs in a machine, the real fnox
// and rbw, and a made-up vault. The line goes over this PC's own network, because VMware's channel has no way back to
// the host itself. What that channel does in a real machine is not tested here.
// Usage: node tests/live-vm.cjs <playwright module path> <folder with fnox.exe>
process.env.VAULT_DESKTOP_PIPE = String(process.pid) // apart from other suites
const { chromium } = require(process.argv[2])
const { spawn, spawnSync } = require('child_process'), http = require('http'), net = require('net'), fs = require('fs'), os = require('os'), path = require('path')
const make = require('../../rbw-windows/tests/server.cjs'), A = make(4, true, 'sam@example.com')
const srv = http.createServer((q, r) => { q.url = q.url.replace(/^\/[^/]+/, ''); A.srv.emit('request', q, r) })
const dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), 'vault-desktop-vm-'))), out = '.impeccable/review/vm-', prefix = `vdvm${process.pid}-`, rbw = path.resolve('src-tauri/target/debug/rbw/rbw.exe'), exe = path.resolve('agent-cli/target/debug/vault-agent.exe'), fnox = path.resolve(process.argv[3], 'fnox.exe')
const profiles = () => fs.readdirSync(process.env.LOCALAPPDATA).filter((d) => d.startsWith('rbw-' + prefix)), hello = path.join(dir, 'hello'), work = path.join(dir, 'my project'), claude = path.join(dir, 'claude.exe'), LINK = String(41000 + process.pid % 9000)
const KEY = 'old-pass', seen = [], kids = []
/** Each machine has its own user folder. Its helper can't fall back to the pipe, because that has another name there. */
const machine = (n) => ({ ...process.env, VAULT_DESKTOP_PIPE: 'none', VAULT_DESKTOP_LINK: LINK, VAULT_AGENT_HOME: path.join(dir, n), FNOX_CONFIG_DIR: path.join(dir, 'conf'), FNOX_AUDIT_PATH: path.join(dir, 'audit.log'), PATH: path.dirname(fnox) + ';' + process.env.PATH })
const start = (file, args, env, input) => { const p = spawn(file, args, { cwd: work, env }); kids.push(p); const x = { p, out: '', err: '' }; if (input !== null) p.stdin.end(input); p.stdout.on('data', (d) => (x.out += d)); p.stderr.on('data', (d) => (x.err += d)); x.done = new Promise((ok) => p.on('close', (c) => { x.code = c; seen.push(x.out, x.err); ok(x) })); return x }
const web = http.createServer((q, r) => r.end('you sent ' + q.headers.authorization)), flat = (s) => s.replace(/[│\s]+/g, ' ')
const show = ['node', '-p', "process.env.API + ' ' + Buffer.from(process.env.API || '').toString('base64')"]
let app, fail = 0, nth = 0
/** A person's terminal, started by something that has since closed. */
const person = (args, env) => {
  const to = path.join(dir, `person${++nth}.json`), inner = `const r=require('child_process').spawnSync(${JSON.stringify(fnox)},${JSON.stringify(args)},{encoding:'utf8',input:'',windowsHide:true,timeout:30000});const f=require('fs');f.writeFileSync(${JSON.stringify(to + '.p')},JSON.stringify({out:r.stdout,err:r.stderr,code:r.status}));f.renameSync(${JSON.stringify(to + '.p')},${JSON.stringify(to)})`
  spawnSync(process.execPath, ['-e', `setTimeout(()=>process.exit(),150);require('child_process').spawn(process.execPath,['-e',${JSON.stringify('setTimeout(()=>{' + inner + '},500)')}],{detached:true,stdio:'ignore',windowsHide:true}).unref()`], { cwd: work, env })
  return new Promise((ok, no) => { const end = Date.now() + 35000, w = setInterval(() => { if (fs.existsSync(to)) { clearInterval(w); ok(JSON.parse(fs.readFileSync(to))) } else if (Date.now() > end) { clearInterval(w); no(new Error('fnox never finished')) } }, 100) })
}
web.listen(0, '127.0.0.1', () => srv.listen(0, '127.0.0.1', async () => {
  try {
    fs.writeFileSync(hello, 'yes'); fs.mkdirSync(work); fs.copyFileSync(process.execPath, claude); fs.copyFileSync('agent-cli/provider.lua', 'agent-cli/target/debug/provider.lua')
    app = spawn('src-tauri/target/debug/vault-desktop.exe', { env: { ...process.env, VAULT_DESKTOP_LINK: LINK, VAULT_DESKTOP_DIR: path.join(dir, 'data'), WEBVIEW2_USER_DATA_FOLDER: path.join(dir, 'web'), VAULT_DESKTOP_RBW_PREFIX: prefix, VAULT_DESKTOP_RBW_SERVER: `http://127.0.0.1:${srv.address().port}/{email}`, VAULT_DESKTOP_HELLO: hello, VAULT_DESKTOP_HEADLESS: '1', WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9348' } })
    let p
    for (let n = 0; n < 24 && !p; n++) { await new Promise((r) => setTimeout(r, 400)); try { const b = await chromium.connectOverCDP('http://127.0.0.1:9348'); const q = b.contexts()[0].pages()[0]; q.setDefaultTimeout(6000); await q.locator('h1').waitFor(); p = q } catch {} }
    const errs = []; p.on('pageerror', (e) => errs.push(e.message))
    const t = async (name, f) => { try { await f(); console.log('ok   ' + name) } catch (e) { fail++; console.log('FAIL ' + name + '\n     ' + e.message.split('\n').slice(0, 6).join('\n     ')); await p.screenshot({ path: out + 'fail-' + fail + '.png' }); for (let n = 0; n < 3; n++) await p.keyboard.press('Escape') } }
    const eq = (a, b) => { const [x, y] = [a, b].map((v) => JSON.stringify(v)); if (x !== y) throw new Error(`got ${x}, wanted ${y}`) }, yes = (x, why) => { if (!x) throw new Error(why) }, btn = (name) => p.getByRole('button', { name, exact: true }), has = (s) => p.getByText(s).first().waitFor(), row = (n) => p.locator('#items [role=option]').filter({ has: p.getByText(n, { exact: true }) })
    const none = () => p.locator('dialog').waitFor({ state: 'detached' }), until = async (f, why) => { for (let n = 0; n < 60; n++) { if (await f()) return; await new Promise((r) => setTimeout(r, 100)) } throw new Error('never happened: ' + why) }
    const allow = async (how, shot) => { await btn('Allow').waitFor({ timeout: 12000 }); if (how) await p.getByLabel(how).check(); if (shot) await p.screenshot({ path: out + shot + '.png' }); await btn('Allow').click(); await none() }
    const pane = async (n) => { await p.keyboard.press('Control+,'); await p.locator('dialog nav').getByRole('button', { name: n }).click(); await p.getByRole('heading', { name: n, exact: true }).waitFor() }
    const menu = async (s, item) => { await p.locator(`[role=treeitem][title="${s}"]`).first().click({ button: 'right' }); await p.getByRole('menuitem', { name: item }).click() }
    const code = async (name) => { await p.getByLabel('Name', { exact: true }).fill(name); await btn('Get a code').click(); return (await p.locator('ol code').last().innerText()).split(' ').pop() }
    const saved = () => JSON.parse(fs.readFileSync(path.join(dir, 'data', 'agents.json'), 'utf8')), oxy = machine('oxy'), subsea = machine('subsea'), find = async (env) => JSON.parse((await start(exe, ['find'], env).done).out)
    await p.getByRole('button', { name: 'Add account' }).last().click(); await p.getByLabel('Email').fill(A.EMAIL); await p.getByLabel('Name in the sidebar').fill('Mine'); await p.locator('footer').getByRole('button', { name: 'Add account' }).click(); await p.getByLabel('Master password').fill(A.PASS); await p.keyboard.press('Enter'); await row('Item 0').waitFor()
    let key, ref

    await t('nothing listens until a machine is added', async () => { await pane('Virtual machines'); await btn('Turn on').click(); await p.getByLabel('Name', { exact: true }).waitFor(); yes(await new Promise((r) => { const s = net.connect(+LINK, '127.0.0.1', () => { s.destroy(); r(false) }); s.on('error', () => r(true)) }), 'the port is open') })
    await t('a wrong code is refused, the right one pairs, and it works once', async () => {
      const c = await code('Oxy'); const bad = await start(exe, ['pair', 'AAAAA-AAAAA-AAAAA-AAAAA'], oxy).done; eq([bad.code, /didn't accept this code/.test(bad.err)], [1, true]); await p.screenshot({ path: out + 'pair.png' })
      const x = await start(exe, ['pair', c.toLowerCase()], oxy).done; eq([x.code, /Paired as Oxy/.test(x.out)], [0, true]); await p.getByRole('heading', { name: 'Oxy' }).waitFor()
      eq((await start(exe, ['pair', c], subsea).done).code, 1); const y = await start(exe, ['pair', await code('Subsea')], subsea).done; eq(y.code, 0); await p.getByRole('heading', { name: 'Subsea' }).waitFor() })
    await t('the shared key is not in plain text on either side', async () => { const k = saved().vms[0].key; for (const x of [k, JSON.parse(fs.readFileSync(path.join(dir, 'oxy', 'link.json'))).key]) yes(Buffer.from(x, 'base64').length > 100, 'not protected') })
    await t('a machine sees nothing until something is picked for it, and then only that', async () => {
      await p.keyboard.press('Escape'); await none(); await menu('Home', 'Let agents use this'); await has(/Agents can ask/)
      const x = await find(oxy); eq([x.items, /this virtual machine/.test(x.note)], [[], true])
      await pane('Virtual machines'); await p.getByRole('region', { name: 'Oxy' }).getByRole('checkbox').check(); await until(() => saved().vms[0].places.length === 1, 'saved'); await p.screenshot({ path: out + 'pane.png' }); await p.keyboard.press('Escape'); await none()
      const y = await find(oxy); eq(y.items.map((i) => i.name).sort(), ['Item 1', 'Item 3', 'Item keyed']); key = y.items.find((i) => i.name === 'Item keyed').item; ref = key.split(':')[1]; eq((await find(subsea)).items, []) })
    await t('another machine can\'t use that item, not even by its reference', async () => { const x = await start(exe, ['run', '--env', 'API=' + key, '--', ...show], subsea).done; eq([x.code, /No item with that reference/.test(x.err), await btn('Allow').count()], [1, true, 0]) })
    await t('a program runs in the machine after a yes that names it, with the key hidden in its output', async () => {
      const r = start(exe, ['run', '--env', 'API=' + key, '--set', 'MODE=x', '--', ...show], oxy); await has(/in Oxy use Item keyed\?/); await has(/can't check what Oxy really runs/); eq(await p.getByLabel('Always').count(), 0); const s = await p.locator('dialog pre').innerText(); yes(/node/.test(s) && s.includes('MODE=x') && s.includes('in ' + work), s)
      await allow('Until the vault locks', 'run'); const x = await r.done; eq([x.code, x.out.trim()], [0, '[hidden] [hidden]']); eq((await start(exe, ['run', '--env', 'API=' + key, '--set', 'MODE=x', '--', ...show], oxy).done).out.trim(), '[hidden] [hidden]') })
    await t('that yes is not for another machine or for this PC', async () => {
      await pane('Virtual machines'); await p.getByRole('region', { name: 'Subsea' }).getByRole('checkbox').check(); await until(() => saved().vms[1].places.length === 1, 'saved'); await p.keyboard.press('Escape'); await none()
      for (const env of [subsea, { ...process.env, VAULT_AGENT_HOME: path.join(dir, 'nobody') }]) { const r = start(exe, ['run', '--env', 'API=' + key, '--set', 'MODE=x', '--', ...show], env); await btn('Deny').click(); eq((await r.done).code, 1); await none() } })
    await t('its input, exit code and a stop from this PC reach a running program', async () => {
      const r = start(exe, ['run', '--env', 'API=' + key, '--', 'node', '-e', "process.stdin.on('data',d=>console.log('got '+d)).on('end',()=>process.exit(7))"], oxy, 'hi'); await allow(); const x = await r.done; eq([x.code, x.out.trim()], [7, 'got hi'])
      const q = start(exe, ['run', '--env', 'API=' + key, '--', 'node', '-e', "console.log('up');setInterval(()=>{},1e3)"], oxy, null); await allow(); await until(() => q.out.includes('up'), 'started'); await pane('Agent access'); await btn('Stop').click(); await q.done; await until(async () => !(await btn('Stop').count()), 'off the list'); await p.keyboard.press('Escape'); await none() })
    await t('a web request goes out from this PC, and the key never reaches the machine', async () => { const r = start(exe, ['request', 'GET', `http://127.0.0.1:${web.address().port}/`, '--item', key], oxy); await allow('Always'); eq(JSON.parse((await r.done).out).body, 'you sent Bearer [hidden]'); eq(saved().rules.map((x) => [x.kind, x.vm === saved().vms[0].id]), [['request', true]]) })
    await t('an agent in the machine gets the tools that work there', async () => {
      const r = start(exe, ['mcp'], oxy, null), ask = (id, method, params = {}) => r.p.stdin.write(JSON.stringify({ jsonrpc: '2.0', id, method, params }) + '\n'); ask(1, 'initialize'); ask(2, 'tools/list'); ask(3, 'tools/call', { name: 'find_secrets', arguments: { query: 'keyed' } }); await until(() => r.out.trim().split('\n').length === 3, 'answers'); r.p.stdin.end(); await r.done
      const by = Object.fromEntries(r.out.trim().split('\n').map((l) => JSON.parse(l)).map((m) => [m.id, m.result])); eq([by[2].tools.map((x) => x.name), /virtual machine/.test(by[1].instructions), by[3].content[0].text.includes('Item keyed')], [['find_secrets', 'http_request'], true, true]) })
    await t('files and sign-ins are left to this PC', async () => { fs.writeFileSync(path.join(work, '.env'), 'A_KEY=x\n'); const x = await start(exe, ['names', '.env'], oxy).done; eq([x.code, /Do it on the PC/.test(x.err)], [1, true]) })
    fs.writeFileSync(path.join(work, 'fnox.toml'), `[secrets]\nAPI = { provider = "vault-desktop", value = "${ref}/password", if_missing = "error" }\n`)
    await t('fnox in the machine: an agent runs it through us, with the output hidden', async () => {
      eq((await start(exe, ['fnox-setup'], oxy).done).code, 0); const r = start(exe, ['fnox', '--', ...show], oxy); await has(/in Oxy use Item keyed\?/); await allow('Until the vault locks'); const x = await r.done; eq([x.code, x.out.trim()], [0, '[REDACTED] [hidden]']) })
    await t('fnox in the machine: an agent that runs it itself gets nothing, not even a question', async () => { const x = await start(claude, ['-e', `const r=require('child_process').spawnSync(${JSON.stringify(fnox)},['get','API'],{encoding:'utf8',input:''});console.log(r.stdout,r.stderr);process.exit(r.status)`], oxy).done; yes(x.code !== 0 && /Agents can't use fnox directly/.test(flat(x.out)), x.out); eq(await btn('Allow').count(), 0); const y = await start(exe, ['fnox-read', ref], oxy).done; eq([y.code, /Only fnox/.test(y.err)], [1, true]) })
    await t('fnox in the machine: a person is asked here, and gets the key there', async () => { const r = person(['exec', '--no-redact', '--', ...show], oxy); await has(/Let Fnox in Oxy|Let fnox in Oxy/); await allow(); const x = await r; eq([x.code, x.out.trim()], [0, `${KEY} ${Buffer.from(KEY).toString('base64')}`]); const g = person(['get', 'API'], oxy); await has(/straight to whoever ran it in Oxy/); await allow(); eq((await g).out.trim(), KEY) })
    await t('noise on the line and a caller without the key change nothing', async () => { for (const b of [Buffer.alloc(5000, 65), Buffer.from([0, 4, ...Buffer.from('pair'), 0, 3, 1, 2, 3])]) await new Promise((r) => { const s = net.connect(+LINK, '127.0.0.1', () => s.end(b)); s.on('error', r); s.on('close', r) }); eq((await find(oxy)).items.length, 3) })
    await t('no longer shared with agents means no longer for a machine', async () => { await menu('Home', 'Stop sharing with agents'); await until(() => saved().vms.every((v) => !v.places.length), 'dropped'); eq((await find(oxy)).items, []) })
    await t('a removed machine is refused, and its approvals are gone', async () => { await pane('Virtual machines'); await btn('Remove Oxy').click(); await until(() => saved().vms.length === 1, 'removed'); eq(saved().rules, []); const x = await start(exe, ['find'], oxy).done; eq([x.code, /doesn't accept this virtual machine/.test(x.err)], [1, true]); eq((await start(exe, ['unpair'], oxy).done).code, 0) })
    await t('no key reached an agent or the disk', async () => { const all = seen.join('\n'); for (const s of [KEY, Buffer.from(KEY).toString('base64')]) { if (all.includes(s)) throw new Error('agent saw ' + s); for (const f of ['agents.json', 'agents-log.json']) if (fs.readFileSync(path.join(dir, 'data', f), 'utf8').includes(s)) throw new Error(f + ' has ' + s) } })
    console.log(errs.length ? 'page errors: ' + errs.join(' | ') : 'no page errors')
  } catch (e) { fail++; console.log('FAIL', e.message) }
  for (const k of kids) if (k.exitCode === null) k.kill()
  if (app.exitCode === null) { const g = new Promise((r) => app.on('exit', r)); app.kill(); await g }
  for (const d of profiles()) { spawnSync(rbw, ['stop-agent'], { env: { ...process.env, RBW_PROFILE: d.slice(4) } }); for (const r of [process.env.LOCALAPPDATA, process.env.APPDATA]) fs.rmSync(path.join(r, d), { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }) }
  await new Promise((r) => setTimeout(r, 600)); fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 })
  console.log(fail + ' failed'); process.exit(fail ? 1 : 0)
}))
