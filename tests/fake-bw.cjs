// Stands in for the Bitwarden CLI in tests. Same commands, prompts and JSON shapes; synthetic data only.
const fs = require('fs'), path = require('path')
const args = process.argv.slice(2), env = process.env, dir = env.BITWARDENCLI_APPDATA_DIR
const file = path.join(dir, 'data.json')
const db = fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')) : {}
const save = () => fs.writeFileSync(file, JSON.stringify(db))
fs.appendFileSync(path.join(dir, 'log.txt'), args.join(' ') + '\n')
const reply = (o) => process.stdout.write(JSON.stringify(o), () => process.exit(o.success ? 0 : 1))
const ok = (data) => reply({ success: true, data }), bad = (message) => reply({ success: false, message })
const list = (data) => ok({ object: 'list', data })
const pass = env[args[args.indexOf('--passwordenv') + 1]]
const open = () => { db.session = 'session-' + Math.random(); save(); ok({ object: 'message', title: 'Open', message: 'x', raw: db.session }) }
const ask = (q, then) => { process.stderr.write('? ' + q + ' '); process.stdin.once('data', (d) => { process.stderr.write('? ' + q + ' ' + d); then(String(d).trim()) }) }
const day = '2026-05-01T10:00:00.000Z', base = { object: 'item', organizationId: null, folderId: null, collectionIds: [], notes: null, favorite: false, reprompt: 0, fields: [], passwordHistory: [], creationDate: day, revisionDate: day, deletedDate: null }
const login = (id, name, username, o = {}) => ({ ...base, id, type: 1, name, login: { username, password: 'fake-secret-' + id.slice(1), totp: null, uris: [{ match: null, uri: `https://${name.toLowerCase().replace(/\W/g, '')}.example` }] }, ...o })
const router = login('i1', 'Main router', 'admin', { folderId: 'f2', favorite: true, fields: [{ name: 'Setup PIN', value: 'fake-secret-pin', type: 1 }, { name: 'Serial', value: 'RT-1', type: 0 }], passwordHistory: [{ password: 'fake-secret-old', lastUsedDate: day }] })
router.login.totp = 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ'
const items = [router, login('i2', 'Porch camera', 'viewer', { folderId: 'f3' }), login('i3', 'Streaming', 'family', { organizationId: 'o1', collectionIds: ['c1'] }), login('i4', 'Bank', 'sam', { reprompt: 1 }), { ...base, id: 'i5', type: 2, name: 'Wifi note', notes: 'Guest network', secureNote: { type: 0 } }]

const [cmd, what] = args.filter((a) => a !== '--response')
if (cmd === 'config') { db.server = args.at(-1); save(); ok({ object: 'message', title: 'Saved', message: null }) }
else if (cmd === 'login') {
  const email = what, method = args.includes('--method')
  if (pass !== 'demo-pass') bad('Invalid master password. Confirm your email is correct and your account was created on vault.bitwarden.com.')
  else if (email.startsWith('two') && !method) process.stderr.write('? Two-step login method: (Use arrow keys)')
  else {
    const done = () => { db.user = email; open() }
    if (method) ask('Two-step login code:', (c) => (c === '123456' ? done() : bad('Two-step token is invalid. Try again.')))
    else if (email.startsWith('device')) ask('New device verification required. Enter OTP sent to login email:', (c) => (c === '123456' ? done() : bad('Invalid New Device OTP. Try again.')))
    else done()
  }
  if (email.startsWith('two') && !method) setTimeout(() => {}, 60000)
}
else if (!db.user) bad('You are not logged in.')
else if (cmd === 'unlock') pass === 'demo-pass' ? open() : bad('Invalid master password.')
else if (cmd === 'lock') { delete db.session; save(); ok({ object: 'message', title: 'Locked' }) }
else if (cmd === 'logout') { delete db.user; save(); ok({ object: 'message', title: 'Out' }) }
else if (!db.session || env.BW_SESSION !== db.session) bad('Vault is locked.')
else if (cmd === 'sync') ok({ object: 'message', title: 'Syncing complete.' })
else if (cmd === 'list' && what === 'items') list(args.includes('--trash') ? [login('i9', 'Old forum', 'sam', { deletedDate: day })] : args.includes('--archived') ? [] : items)
else if (what === 'folders') list([{ object: 'folder', id: null, name: 'No Folder' }, { object: 'folder', id: 'f1', name: 'Home' }, { object: 'folder', id: 'f2', name: 'Home/Network' }, { object: 'folder', id: 'f3', name: 'Home/Network/Cameras' }])
else if (what === 'collections') list([{ object: 'collection', id: 'c1', organizationId: 'o1', name: 'House/Streaming' }])
else if (what === 'organizations') list([{ object: 'organization', id: 'o1', name: 'Test Family', status: 2, type: 2, enabled: true }])
else bad('Unknown command: ' + cmd)
