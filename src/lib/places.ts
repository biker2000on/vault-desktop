import type { Place } from './types'

export const leaf = (p: string) => p.slice(p.lastIndexOf('/') + 1)
export const parent = (p: string) => (p.includes('/') ? p.slice(0, p.lastIndexOf('/')) : '')
export const join = (a: string, b: string) => (a ? `${a}/${b}` : b)
export const within = (p: string, root: string) => p === root || p.startsWith(root + '/')
export const cleanPath = (p: string) => p.split('/').map((s) => s.trim()).filter(Boolean).join('/')

export interface Node { path: string; name: string; id: string | null; readOnly: boolean; children: Node[] }

/** Turns flat "A/B/C" names into a tree. A missing ancestor becomes a node with a null id. */
export function buildTree(places: Place[]): Node[] {
  const roots: Node[] = []
  const map = new Map<string, Node>()
  const ensure = (path: string): Node => {
    const hit = map.get(path)
    if (hit) return hit
    const n: Node = { path, name: leaf(path), id: null, readOnly: false, children: [] }
    map.set(path, n)
    const up = parent(path)
    ;(up ? ensure(up).children : roots).push(n)
    return n
  }
  for (const p of places) { const n = ensure(p.path); n.id = p.id; n.readOnly = !!p.readOnly }
  const sort = (l: Node[]) => { l.sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' })); l.forEach((n) => sort(n.children)) }
  sort(roots)
  return roots
}

export interface Rename { id: string; from: string; to: string }
export interface Plan { changes: Rename[]; error: string | null }

/** Every stored name that must change so that `from` becomes `to`. `siblings` are all places of one owner and kind. */
export function planMove(siblings: Place[], from: string, to: string): Plan {
  to = cleanPath(to)
  if (!to) return { changes: [], error: 'Enter a name.' }
  if (to === from) return { changes: [], error: null }
  if (within(to, from)) return { changes: [], error: `${leaf(from)} can't be moved inside itself.` }
  const moving = siblings.filter((p) => within(p.path, from))
  const rest = siblings.filter((p) => !within(p.path, from))
  const key = to.toLowerCase()
  if (rest.some((p) => within(p.path.toLowerCase(), key))) return { changes: [], error: `${to} already exists. Choose another name.` }
  return { changes: moving.map((p) => ({ id: p.id, from: p.path, to: to + p.path.slice(from.length) })), error: null }
}
