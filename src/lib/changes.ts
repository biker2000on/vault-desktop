// Works out what to tell the server from how the window's copy of a vault changed. Undo is the same thing backwards.
import type { Item, Place } from './types'

export type Op =
  | { op: 'addFolder'; ref: string; path: string }
  | { op: 'renameFolders'; changes: { id: string; path: string }[] }
  | { op: 'removeFolders'; ids: string[] }
  | { op: 'move'; ids: string[]; folder: string | null }
  | { op: 'collections'; org: string; ids: string[]; add: string[]; remove: string[] }
  | { op: 'favorite'; ids: string[]; on: boolean }
  | { op: 'trash' | 'restore' | 'purge' | 'archive' | 'unarchive'; ids: string[] }
  | { op: 'share'; ids: string[]; org: string; cols: string[] }
  | { op: 'addCollection'; ref: string; org: string; path: string; like: string | null }
  | { op: 'renameCollections'; org: string; changes: { id: string; path: string }[] }
  | { op: 'removeCollections'; org: string; ids: string[] }
  | { op: 'removeSends'; ids: string[] }

export type Spot = Pick<Item, 'folder' | 'cols' | 'fav' | 'deleted' | 'archived'>
/** One vault's changes: each entry holds the state before and after, or null where it did not exist. */
export interface Patch {
  acc: string
  places: { id: string; before: Place | null; after: Place | null }[]
  items: { id: string; org: string | null; before: Spot; after: Spot }[]
}
export interface Snap { places: Place[]; items: Map<string, { acc: string; org: string | null; spot: Spot }> }

const spot = (i: Item): Spot => ({ folder: i.folder, cols: [...i.cols], fav: i.fav, deleted: i.deleted, archived: !!i.archived })
export const snap = (places: Place[], items: Item[]): Snap => ({ places: places.map((p) => ({ ...p })), items: new Map(items.map((i) => [i.id, { acc: i.acc, org: i.org, spot: spot(i) }])) })
const same = (a: Spot, b: Spot) => a.folder === b.folder && a.fav === b.fav && !a.deleted === !b.deleted && !a.archived === !b.archived && a.cols.length === b.cols.length && a.cols.every((c) => b.cols.includes(c))

/** `accOf` finds the vault behind an organization's collection. Folders belong to a vault directly. */
export function compare(a: Snap, b: Snap, accOf: (p: Place) => string = (p) => p.owner): Patch[] {
  const out = new Map<string, Patch>()
  const of = (acc: string) => out.get(acc) ?? out.set(acc, { acc, places: [], items: [] }).get(acc)!
  const was = new Map(a.places.map((p) => [p.id, p])), now = new Map(b.places.map((p) => [p.id, p]))
  for (const id of new Set([...was.keys(), ...now.keys()])) {
    const before = was.get(id) ?? null, after = now.get(id) ?? null
    if (before?.path !== after?.path) of(accOf((before ?? after)!)).places.push({ id, before, after })
  }
  for (const [id, x] of a.items) { const y = b.items.get(id); if (y && !same(x.spot, y.spot)) of(x.acc).items.push({ id, org: x.org, before: x.spot, after: y.spot }) }
  return [...out.values()]
}
export const invert = (p: Patch): Patch => ({ acc: p.acc, places: p.places.map((x) => ({ id: x.id, before: x.after, after: x.before })), items: p.items.map((x) => ({ ...x, before: x.after, after: x.before })) })

/** A folder that was made again has a new id, so older undo steps have to follow it. */
export function relabel(p: Patch, ids: Map<string, string>): Patch {
  const id = (x: string) => ids.get(x) ?? x, s = (x: Spot): Spot => ({ ...x, folder: x.folder && id(x.folder), cols: x.cols.map(id) }), pl = (x: Place | null) => x && { ...x, id: id(x.id), ...(x.like ? { like: id(x.like) } : {}) }
  return { acc: p.acc, places: p.places.map((x) => ({ id: id(x.id), before: pl(x.before), after: pl(x.after) })), items: p.items.map((x) => ({ ...x, before: s(x.before), after: s(x.after) })) }
}

export function toOps(p: Patch): Op[] {
  const raw = (id: string) => id.slice(p.acc.length + 1), ops: Op[] = []
  const group = <K>(key: (x: Patch['items'][number]) => K | undefined) => {
    const m = new Map<string, { key: K; ids: string[] }>()
    for (const x of p.items) { const k = key(x); if (k === undefined) continue; const s = JSON.stringify(k); (m.get(s) ?? m.set(s, { key: k, ids: [] }).get(s)!).ids.push(raw(x.id)) }
    return [...m.values()]
  }
  const orgs = (list: Patch['places']) => [...new Set(list.map((x) => (x.before ?? x.after)!).filter((x) => x.kind === 'col').map((x) => x.owner))]
  const isCol = (x: Patch['places'][number]) => (x.before ?? x.after)!.kind === 'col'
  for (const x of p.places) if (!x.before) { const a = x.after!; ops.push(a.kind === 'col' ? { op: 'addCollection', ref: raw(x.id), org: raw(a.owner), path: a.path, like: a.like ? raw(a.like) : null } : { op: 'addFolder', ref: raw(x.id), path: a.path }) }
  const renamed = p.places.filter((x) => x.before && x.after), names = (list: Patch['places']) => list.map((x) => ({ id: raw(x.id), path: x.after!.path }))
  if (renamed.some((x) => !isCol(x))) ops.push({ op: 'renameFolders', changes: names(renamed.filter((x) => !isCol(x))) })
  for (const o of orgs(renamed)) ops.push({ op: 'renameCollections', org: raw(o), changes: names(renamed.filter((x) => x.after!.owner === o)) })
  const flip = (on: boolean) => group((x) => (!x.before.deleted === !x.after.deleted || !!x.after.deleted !== on ? undefined : on))
  for (const g of flip(false)) ops.push({ op: 'restore', ids: g.ids })
  // Undo steps made from a move say nothing about the archive.
  for (const g of group((x) => (x.after.archived === undefined || x.before.archived === undefined || x.before.archived === x.after.archived ? undefined : x.after.archived))) ops.push({ op: g.key ? 'archive' : 'unarchive', ids: g.ids })
  // Marking a favorite also sends the item's old folder, so it goes before any move.
  for (const g of group((x) => (x.before.fav === x.after.fav ? undefined : x.after.fav))) ops.push({ op: 'favorite', ids: g.ids, on: g.key })
  for (const g of group((x) => (x.before.folder === x.after.folder ? undefined : { f: x.after.folder }))) ops.push({ op: 'move', ids: g.ids, folder: g.key.f && raw(g.key.f) })
  for (const g of group((x) => {
    const add = x.after.cols.filter((c) => !x.before.cols.includes(c)), remove = x.before.cols.filter((c) => !x.after.cols.includes(c))
    return x.org && (add.length || remove.length) ? { org: x.org, add, remove } : undefined
  })) ops.push({ op: 'collections', org: raw(g.key.org), ids: g.ids, add: g.key.add.map(raw), remove: g.key.remove.map(raw) })
  for (const g of flip(true)) ops.push({ op: 'trash', ids: g.ids })
  const gone = p.places.filter((x) => !x.after), ids = (list: Patch['places']) => list.map((x) => raw(x.id))
  if (gone.some((x) => !isCol(x))) ops.push({ op: 'removeFolders', ids: ids(gone.filter((x) => !isCol(x))) })
  for (const o of orgs(gone)) ops.push({ op: 'removeCollections', org: raw(o), ids: ids(gone.filter((x) => x.before!.owner === o)) })
  return ops
}
