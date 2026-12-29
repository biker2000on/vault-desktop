export type ItemType = 'login' | 'card' | 'note' | 'identity' | 'ssh'
export type Line = 'red' | 'green' | 'sky' | 'orange' | 'violet'

/** The program that talks to Bitwarden for an account. */
export type Engine = 'rbw' | 'bw'

export interface Account { id: string; name: string; email: string; server: string; line: Line; locked: boolean; synced: number; engine?: Engine }
export interface Org { id: string; acc: string; name: string; role: 'admin' | 'member'; canAdd?: boolean }

/** Bitwarden stores folders and collections as flat names containing "/". `owner` is an account id or an org id. */
export interface Place { id: string; kind: 'folder' | 'col'; owner: string; path: string; readOnly?: boolean
  /** Whether this person may rename or delete the collection. */
  manage?: boolean
  /** For a new collection: the one whose people should be able to use it. */
  like?: string | null }

/** `kind`: 0 text, 1 hidden, 2 yes or no, 3 linked to another value. `from` is its position in the stored item. */
export interface CustomField { name: string; value: string; hidden: boolean; kind?: number; from?: number }
export interface Item {
  id: string; acc: string; type: ItemType; name: string
  data: Record<string, string>
  uris: string[]; notes: string; fields: CustomField[]
  folder: string | null; org: string | null; cols: string[]
  fav: boolean; created: number; changed: number
  history: { value: string; until: number }[]
  deleted: number | null
  /** False for shared items this person may only look at. */
  edit?: boolean
  archived?: boolean
  /** Bitwarden asks for the master password again before showing it. */
  reprompt?: boolean
  /** Why the contents can't be edited here, if they can't. */
  fixed?: string | null
  /** This copy has its hidden values, because the master password was given again. */
  opened?: boolean
  files?: number
  fileList?: Attached[]
  passkeys?: number
  /** Empty when the item asks for the master password again, even while it is open. */
  passkeyList?: { id: string; site: string; user: string; added: string }[]
  rev?: string
}

/** `old` ones are stored in a way only Bitwarden's own apps read. */
export interface Attached { id: string; name: string; size: number; old: boolean }
/** Something shared through a link. The text and the link stay in Rust until asked for. */
export interface Send {
  id: string; acc: string; name: string; notes: string | null; hidden: boolean
  /** Its file's name, if it isn't text. */
  file: string | null; size: number | string | null
  /** Only for named email addresses, which can't be changed here. */
  byEmail: boolean
  maxAccessCount: number | null; accessCount: number; disabled: boolean; hideEmail: boolean; hasPassword: boolean
  expirationDate: string | null; deletionDate: string; revisionDate: string
}
/** What the Send form gives back. No password leaves the old one, an empty one removes it. */
export interface SendDraft { name: string; notes: string; text?: string; hidden: boolean; maxAccess: number | null; expires: string | null; deletes: string; password?: string; disabled: boolean; hideEmail: boolean }

export type Scope =
  | { kind: 'all' } | { kind: 'fav' } | { kind: 'trash' } | { kind: 'archive' }
  | { kind: 'vault'; acc: string } | { kind: 'nofolder'; acc: string }
  | { kind: 'org'; org: string }
  | { kind: 'place'; place: 'folder' | 'col'; owner: string; path: string }

export interface FieldSpec { key: string; label: string; hidden?: boolean; mono?: boolean }
export const TYPE_LABEL: Record<ItemType, string> = { login: 'Login', card: 'Card', note: 'Secure note', identity: 'Identity', ssh: 'SSH key' }
export const TYPE_FIELDS: Record<ItemType, FieldSpec[]> = {
  login: [{ key: 'username', label: 'Username' }, { key: 'password', label: 'Password', hidden: true, mono: true }, { key: 'totp', label: 'One-time code', hidden: true, mono: true }],
  card: [{ key: 'holder', label: 'Cardholder' }, { key: 'brand', label: 'Brand' }, { key: 'number', label: 'Number', hidden: true, mono: true }, { key: 'expires', label: 'Expires' }, { key: 'code', label: 'Security code', hidden: true, mono: true }],
  note: [],
  identity: [{ key: 'fullName', label: 'Full name' }, { key: 'email', label: 'Email' }, { key: 'phone', label: 'Phone' }, { key: 'address', label: 'Address' }, { key: 'company', label: 'Company' }, { key: 'username', label: 'Username' }, { key: 'ssn', label: 'Social security number', hidden: true }, { key: 'passport', label: 'Passport number', hidden: true }, { key: 'license', label: 'License number', hidden: true }],
  ssh: [{ key: 'public', label: 'Public key', mono: true }, { key: 'fingerprint', label: 'Fingerprint', mono: true }, { key: 'private', label: 'Private key', hidden: true, mono: true }],
}
/** What the editor shows, where that differs from what the item shows. */
export const EDIT_FIELDS: Record<ItemType, FieldSpec[]> = {
  ...TYPE_FIELDS,
  card: [{ key: 'holder', label: 'Cardholder' }, { key: 'brand', label: 'Brand' }, { key: 'number', label: 'Number', hidden: true, mono: true }, { key: 'expMonth', label: 'Expiry month' }, { key: 'expYear', label: 'Expiry year' }, { key: 'code', label: 'Security code', hidden: true, mono: true }],
  identity: [{ key: 'title', label: 'Title' }, { key: 'firstName', label: 'First name' }, { key: 'middleName', label: 'Middle name' }, { key: 'lastName', label: 'Last name' }, { key: 'email', label: 'Email' }, { key: 'phone', label: 'Phone' }, { key: 'address1', label: 'Address' }, { key: 'address2', label: 'Address line 2' }, { key: 'address3', label: 'Address line 3' }, { key: 'city', label: 'City' }, { key: 'state', label: 'State or region' }, { key: 'postalCode', label: 'Postal code' }, { key: 'country', label: 'Country' }, ...TYPE_FIELDS.identity.slice(4)],
}
/** Fills in the values that are only for show, such as a full name, from the ones that are stored. */
export function derive<T extends { type: ItemType; data: Record<string, string> }>(i: T): T {
  const d = i.data, join = (keys: string[], sep: string) => keys.map((k) => d[k]).filter(Boolean).join(sep)
  const set = (k: string, v: string) => { if (v) d[k] = v; else delete d[k] }
  if (i.type === 'card') set('expires', join(['expMonth', 'expYear'], '/'))
  if (i.type === 'identity') {
    set('fullName', join(['title', 'firstName', 'middleName', 'lastName'], ' '))
    set('address', [join(['address1', 'address2', 'address3'], '\n'), join(['city', 'state', 'postalCode'], ', '), d.country].filter(Boolean).join('\n'))
  }
  return i
}
