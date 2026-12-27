import type { Account, Item, ItemType, Org, Place } from './types'

// Synthetic data. Every person, company, address and secret here is invented.
export interface Data { accounts: Account[]; orgs: Org[]; places: Place[]; items: Item[] }

const DAY = 86400000
// path | name | username | host | flags   (t code, f favorite, c card, n note, i identity, k ssh key, d in trash)
const PERSONAL = `
|Library card|0042 7718|library.example|
|Alumni portal|sam.hollis|alumni.example|
|Loyalty number, Fernway Air||fernway.example|n
Home/Network|Main router|admin|router.home.example|tf
Home/Network|Wi-Fi, house||| n
Home/Network|Wi-Fi, guests|||n
Home/Network|DNS filter|admin|dns.home.example|t
Home/Network|Internet provider|sam@example.com|account.brightfiber.example|t
Home/Network|Switch, upstairs|admin|sw-up.home.example|
Home/Network|Switch, garage|admin|sw-garage.home.example|
Home/Network/Cameras|Driveway camera|admin|cam-driveway.home.example|f
Home/Network/Cameras|Barn camera|admin|cam-barn.home.example|
Home/Network/Cameras|Porch camera|admin|cam-porch.home.example|
Home/Network/Cameras|Video recorder|nvr-admin|nvr.home.example|t
Home/Network/Cameras|Camera cloud account|sam@example.com|cloud.optiview.example|t
Home/Network/Servers|Media server|sam|media.home.example|
Home/Network/Servers|Backup box|root|backup.home.example|t
Home/Network/Servers|Backup box SSH|root||k
Home/Network/Servers|Home automation|sam|auto.home.example|tf
Home/Network/Servers|Photo library|sam@example.com|photos.home.example|
Home/Network/Servers|Password for disk encryption|||n
Home/Utilities|Ridge Electric|sam@example.com|ridge-electric.example|
Home/Utilities|County Water|HOL-88213|water.county.example|
Home/Utilities|Propane delivery|sam@example.com|bluetank.example|
Home/Utilities|Trash pickup|sam@example.com|curbside.example|
Home/Appliances|Heat pump app|sam@example.com|warmloop.example|
Home/Appliances|Robot vacuum|sam@example.com|sweepbot.example|
Home/Appliances|3D printer|admin|printer.home.example|f
Home/Appliances|Laser printer|admin|laser.home.example|
Home/Appliances|Washer warranty|||n
Home/Insurance|Homeowner policy|sam@example.com|oakshield.example|t
Home/Insurance|Auto policy|sam@example.com|oakshield.example|t
Money/Banking|Northbank checking|shollis|northbank.example|tf
Money/Banking|Northbank debit card|Sam Hollis||c
Money/Banking|Pinewood Credit Union|sam.hollis|pinewoodcu.example|t
Money/Banking|Pinewood credit card|Sam Hollis||cf
Money/Banking|Joint savings|shollis|northbank.example|t
Money/Investing|Meridian brokerage|sam.hollis|meridian.example|t
Money/Investing|Retirement plan|HOLLIS-S|futureplan.example|t
Money/Taxes|Tax filing|sam@example.com|filetaxes.example|t
Money/Taxes|State revenue account|sam.hollis|revenue.state.example|
Money/Taxes|Filing PIN|||n
Money/Shopping|Everything Store|sam@example.com|everything.example|tf
Money/Shopping|Boltbin Fasteners|sam@example.com|boltbin.example|
Money/Shopping|Millhouse Lumber|sam@example.com|millhouse.example|
Money/Shopping|Used Gear Exchange|samh_gear|usedgear.example|t
Money/Shopping|Paper Lantern Books|sam@example.com|paperlantern.example|
Money/Shopping|Tidewater Outfitters|sam@example.com|tidewater.example|
Money/Shopping|Copperline Electronics|sam@example.com|copperline.example|
Travel|Fernway Air|sam@example.com|fernway.example|t
Travel|Passport details|Sam Hollis||i
Travel|Harbor Hotels|sam@example.com|harborhotels.example|
Travel|Rental car club|HOL2291|roadkey.example|
Travel|Trail permits|sam@example.com|permits.example|
Travel|Campground bookings|sam@example.com|campsites.example|
Health|Patient portal|sam.hollis|valleyclinic.example|t
Health|Dentist|sam@example.com|brightsmile.example|
Health|Pharmacy|sam@example.com|cornerrx.example|
Health|Vision plan|H-55120|clearsight.example|
Social/Forums|Woodworkers board|sam_h|woodboard.example|
Social/Forums|Bike touring forum|longwayround|tourforum.example|
Social/Forums|Beekeepers list|sam_h|beelist.example|
Social/Forums|Home lab board|samlab|labboard.example|t
Social|Photo sharing|samhollis|framed.example|t
Social|Short video app|samhollis|loopy.example|
Social|Messaging backup phrase|||n
Developer|Code hosting|samhollis|codehaven.example|tf
Developer|Code hosting SSH key|samhollis||k
Developer|Package registry|samhollis|registry.example|t
Developer|Cloud console|sam@example.com|console.nimbus.example|t
Developer|Domain registrar|sam@example.com|namedesk.example|t
Developer/API tokens|Weather API|sam@example.com|weatherfeed.example|
Developer/API tokens|Maps API|sam@example.com|tileserve.example|
Developer/API tokens|Backup storage key|sam@example.com|coldstore.example|
Streaming@|Movie night|family@example.com|movienight.example|
Streaming@|Tunewave family plan|family@example.com|tunewave.example|
Streaming@|Kids shows|family@example.com|smallscreen.example|
Streaming@|Audiobooks|family@example.com|longlisten.example|
House@|Alarm panel|hollis|alarmline.example|t
House@|Garage keypad|||n
House@|Pet sitter instructions|||n
House@/Vehicles|Truck registration|sam@example.com|dmv.state.example|
House@/Vehicles|Roadside assistance|HOL-3381|roadhelp.example|
House@/Vehicles|Toll account|family@example.com|tollpass.example|
Kids@|School portal|hollis.parent|school.example|t
Kids@|Lunch account|hollis.parent|lunchline.example|
Kids@|Soccer league|family@example.com|kickabout.example|
Kids@|Pediatrician|hollis.parent|littleoaks.example|
|Old newsletter|sam@example.com|dailydigest.example|d
Money/Shopping|Closed store account|sam@example.com|gonefornow.example|d
`
const WORK = `
|Expense reports|sam@larkspur.example|expenses.example|t
|Payroll|sam@larkspur.example|paydesk.example|tf
My machines|Laptop sign-in|LARKSPUR\\sam||f
My machines|Laptop recovery key|||n
My machines|VPN|sam|vpn.larkspur.example|tf
Clients/Alder Foods|Historian web client|alder-svc|hist.alder.example|
Clients/Alder Foods|Remote access|sam.vendor|remote.alder.example|t
Clients/Alder Foods|Line 2 panel|operator|line2.alder.example|
Clients/Brightwater Utility|SCADA jump host|larkspur01|jump.brightwater.example|t
Clients/Brightwater Utility|Report server|reports|reports.brightwater.example|
Clients/Brightwater Utility|Site contacts|||n
Clients/Cedar Mill|Batch database|batch_ro|db.cedarmill.example|
Clients/Cedar Mill|Engineering portal|sam@larkspur.example|eng.cedarmill.example|t
Clients/Cedar Mill/Archive|Old batch database|batch_ro|db-old.cedarmill.example|
Training|Course platform|sam@larkspur.example|coursely.example|
Training|Certification exam|LKS-20931|examdesk.example|
Infrastructure@|Status page|ops@larkspur.example|status.larkspur.example|t
Infrastructure@|Domain registrar|ops@larkspur.example|namedesk.example|t
Infrastructure@|Certificate authority|ops@larkspur.example|certs.example|t
Infrastructure@/Network|Core firewall|admin|fw.larkspur.example|tf
Infrastructure@/Network|Core switch|admin|core.larkspur.example|
Infrastructure@/Network|Wireless controller|admin|wifi.larkspur.example|t
Infrastructure@/Databases|Production database|app_owner|db-prod.larkspur.example|
Infrastructure@/Databases|Reporting database|report_ro|db-report.larkspur.example|
Infrastructure@/Databases|Staging database|app_owner|db-stage.larkspur.example|
Vendors@|Office supplies|office@larkspur.example|paperandpens.example|
Vendors@|Freight carrier|LARKSPUR-01|swiftfreight.example|
Vendors@|Conference registration|events@larkspur.example|summitreg.example|
Vendors@/Software|Design suite|design@larkspur.example|drawbridge.example|t
Vendors@/Software|Help desk|admin@larkspur.example|helpful.example|t
Vendors@/Software|Video meetings|admin@larkspur.example|roomly.example|t
Vendors@/Software|License server|admin|lic.larkspur.example|
Finance@|Company bank|larkspur-ap|northbank.example|t
Finance@|Company card|Larkspur Works||c
Finance@|Accounting|books@larkspur.example|ledgerline.example|t
Finance@|Sales tax portal|LKS-77120|revenue.state.example|
Marketing@|Newsletter tool|hello@larkspur.example|postbird.example|
Marketing@|Web analytics|hello@larkspur.example|countly.example|
Marketing@|Photo library|hello@larkspur.example|stockroom.example|
Marketing@/Social accounts|Photo sharing|larkspurworks|framed.example|t
Marketing@/Social accounts|Professional network|larkspurworks|colleagues.example|t
|Former intern account|intern@larkspur.example|mail.larkspur.example|d
`
const CLUB = `
|Club email|treasurer@ridgeline.example|mail.ridgeline.example|t
Accounts|Club bank|ridgeline-club|pinewoodcu.example|tf
Accounts|Dues payments|treasurer@ridgeline.example|duesdesk.example|t
Accounts|Club debit card|Ridgeline Club||c
Website|Site admin|treasurer|ridgeline.example|
Website|Event calendar|treasurer@ridgeline.example|gatherly.example|
Events/Fall ride|Permit portal|RIDGE-204|permits.example|
Events/Fall ride|Route map account|treasurer@ridgeline.example|tileserve.example|
Events/Spring cleanup|Volunteer signups|treasurer@ridgeline.example|gatherly.example|
`

export function demo(now = Date.now()): Data {
  let seed = 7331
  const rnd = () => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed / 0x7fffffff }
  const pick = (s: string, n: number) => Array.from({ length: n }, () => s[Math.floor(rnd() * s.length)]).join('')
  const pw = () => pick('abcdefghjkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789!@#%&*?', 14 + Math.floor(rnd() * 8))

  const accounts: Account[] = [
    { id: 'personal', name: 'Personal', email: 'sam.hollis@example.com', server: 'bitwarden.com', line: 'red', locked: false, synced: now - 2 * 60000 },
    { id: 'work', name: 'Larkspur Works', email: 'sam@larkspur.example', server: 'bitwarden.com', line: 'green', locked: false, synced: now - 11 * 60000 },
    { id: 'club', name: 'Ridgeline Club', email: 'treasurer@ridgeline.example', server: 'bitwarden.eu', line: 'sky', locked: true, synced: now - 3 * DAY },
  ]
  const orgs: Org[] = [
    { id: 'org-fam', acc: 'personal', name: 'Hollis Family', role: 'admin' },
    { id: 'org-lark', acc: 'work', name: 'Larkspur Team', role: 'member' },
  ]
  const places: Place[] = [], items: Item[] = []
  const place = (kind: Place['kind'], owner: string, path: string) => {
    let p = places.find((x) => x.kind === kind && x.owner === owner && x.path === path)
    if (!p) places.push((p = { id: `${kind}-${places.length}`, kind, owner, path }))
    return p
  }
  const load = (acc: string, org: string | null, text: string) => {
    for (const line of text.trim().split('\n')) {
      const [rawPath, name, user = '', host = '', fl = ''] = line.split('|')
      const shared = rawPath.includes('@'), path = rawPath.replace('@', '').trim()
      const has = (c: string) => fl.includes(c)
      const type: ItemType = has('c') ? 'card' : has('n') ? 'note' : has('i') ? 'identity' : has('k') ? 'ssh' : 'login'
      const loc = path ? place(shared ? 'col' : 'folder', shared ? org! : acc, path) : null
      const changed = now - Math.floor(rnd() ** 2 * 900 + 0.2) * DAY - Math.floor(rnd() * DAY)
      const data: Record<string, string> =
        type === 'login' ? { username: user, password: pw(), totp: has('t') ? pick('ABCDEFGHIJKLMNOPQRSTUVWXYZ234567', 32) : '' }
        : type === 'card' ? { holder: user, number: '4111 1111 1111 1111', expMonth: '8', expYear: '2029', code: '123' }
        : type === 'identity' ? { firstName: user.split(' ')[0], lastName: user.split(' ').slice(1).join(' '), email: 'sam.hollis@example.com', phone: '555-0142', address1: '18 Example Lane', city: 'Fairview' }
        : type === 'ssh' ? { public: `ssh-ed25519 DEMO${pick('abcdefghijklmnopqrstuvwxyz0123456789', 40)} ${user}`, fingerprint: `SHA256:${pick('abcdefghijklmnopqrstuvwxyz0123456789', 43)}`, private: 'DEMO KEY - NOT A REAL PRIVATE KEY' }
        : {}
      items.push({
        id: `i${items.length}`, acc, type, name, data, uris: host ? [`https://${host}`] : [],
        notes: type === 'note' ? 'Synthetic note. The real text would appear here, hidden from other windows and never written to disk.' : '',
        fields: [], folder: shared ? null : loc?.id ?? null, org: shared ? org : null, cols: shared && loc ? [loc.id] : [],
        fav: has('f'), created: changed - 200 * DAY, changed, deleted: has('d') ? now - 5 * DAY : null,
        history: type === 'login' && rnd() > 0.7 ? [{ value: pw(), until: changed }] : [],
      })
    }
  }
  load('personal', 'org-fam', PERSONAL)
  load('work', 'org-lark', WORK)
  const site = ['Alder', 'Brightwater', 'Cedar Mill', 'Dunmore', 'Eastgate', 'Foxhall']
  let extra = ''
  for (let n = 1; n <= 56; n++) { const id = String(n).padStart(2, '0'); extra += `Infrastructure@/Servers|srv-app-${id}|deploy|srv-app-${id}.larkspur.example|${n % 7 ? '' : 't'}\n` }
  for (let n = 1; n <= 14; n++) extra += `Infrastructure@/Servers|srv-db-${String(n).padStart(2, '0')} SSH|root||k\n`
  for (const s of site) for (const r of ['gateway', 'edge PC', 'data collector']) extra += `Sites@/${s}|${s} ${r}|svc-larkspur|${r.replace(/ /g, '-')}.${s.toLowerCase().replace(/ /g, '')}.example|${r === 'gateway' ? 't' : ''}\n`
  load('work', 'org-lark', extra)
  load('club', null, CLUB)

  const find = (n: string) => items.find((i) => i.name === n)!
  find('Main router').fields = [{ name: 'Serial number', value: 'RT-5528-0093', hidden: false }, { name: 'Setup PIN', value: '903318', hidden: true }]
  find('Main router').notes = 'Settings backup lives on the backup box under /config/router.\nReboot from the garage switch if the web page stops answering.'
  find('Core firewall').notes = 'Change window is Thursday after 6 pm. Tell the on-call person first.'
  find('Freight carrier').cols.push(place('col', 'org-lark', 'Finance').id)
  for (const p of places) if (p.owner === 'org-lark' && /^(Finance|Infrastructure\/Databases)/.test(p.path)) p.readOnly = true
  place('folder', 'personal', 'Travel/Japan 2027')
  return { accounts, orgs, places, items }
}
