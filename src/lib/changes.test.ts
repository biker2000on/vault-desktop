import { describe, expect, it } from 'vitest'
import { compare, invert, relabel, snap, toOps } from './changes'
import type { Item, Place } from './types'

const P = (id: string, path: string, acc = 'a'): Place => ({ id: `${acc}:${id}`, kind: 'folder', owner: acc, path })
const I = (id: string, o: Partial<Item> = {}, acc = 'a'): Item => ({ id: `${acc}:${id}`, acc, type: 'login', name: id, data: {}, uris: [], notes: '', fields: [], folder: null, org: null, cols: [], fav: false, created: 0, changed: 0, history: [], deleted: null, ...o })
const diff = (p1: Place[], i1: Item[], p2: Place[], i2: Item[]) => compare(snap(p1, i1), snap(p2, i2))

describe('changes to save', () => {
  it('moves many items into a new folder in one step, and back', () => {
    const was = [P('f', 'Home')], now = [...was, P('new', 'Home/Garage')]
    const [p] = diff(was, [I('1'), I('2', { folder: 'a:f' }), I('3')], now, [I('1', { folder: 'a:new' }), I('2', { folder: 'a:new' }), I('3')])
    expect(toOps(p)).toEqual([{ op: 'addFolder', ref: 'new', path: 'Home/Garage' }, { op: 'move', ids: ['1', '2'], folder: 'new' }])
    const back = relabel(invert(p), new Map([['a:new', 'a:real']]))
    expect(toOps(back)).toEqual([{ op: 'move', ids: ['1'], folder: null }, { op: 'move', ids: ['2'], folder: 'f' }, { op: 'removeFolders', ids: ['real'] }])
  })
  it('empties a folder before deleting it, and undo makes it again first', () => {
    const [p] = diff([P('f', 'Old')], [I('1', { folder: 'a:f' })], [], [I('1')])
    expect(toOps(p).map((o) => o.op)).toEqual(['move', 'removeFolders'])
    expect(toOps(invert(p))).toEqual([{ op: 'addFolder', ref: 'f', path: 'Old' }, { op: 'move', ids: ['1'], folder: 'f' }])
  })
  it('keeps vaults apart, and handles collections, favorites and trash', () => {
    const a = I('1', { org: 'a:o', cols: ['a:c1', 'a:c2'] }), b = I('9', {}, 'b')
    const ps = diff([], [a, b], [], [{ ...a, cols: ['a:c2', 'a:c3'], fav: true }, { ...b, deleted: 5 }])
    expect(ps.map((p) => p.acc)).toEqual(['a', 'b'])
    expect(toOps(ps[0])).toEqual([{ op: 'favorite', ids: ['1'], on: true }, { op: 'collections', org: 'o', ids: ['1'], add: ['c3'], remove: ['c1'] }])
    expect(toOps(ps[1])).toEqual([{ op: 'trash', ids: ['9'] }])
    expect(toOps(invert(ps[1]))).toEqual([{ op: 'restore', ids: ['9'] }])
  })
  it('changes collections in the vault behind their organization, with the parent to copy access from', () => {
    const C = (id: string, path: string, like?: string): Place => ({ id: `a:${id}`, kind: 'col', owner: 'a:o', path, ...(like ? { like } : {}) }), snaps = (x: Place[], y: Place[]) => compare(snap(x, []), snap(y, []), () => 'a')
    const [p] = snaps([C('1', 'House'), C('2', 'Old')], [C('1', 'Home'), C('n', 'Home/Kids', 'a:1')])
    expect(p.acc).toBe('a')
    expect(toOps(p)).toEqual([{ op: 'addCollection', ref: 'n', org: 'o', path: 'Home/Kids', like: '1' }, { op: 'renameCollections', org: 'o', changes: [{ id: '1', path: 'Home' }] }, { op: 'removeCollections', org: 'o', ids: ['2'] }])
  })
  it('sends nothing when nothing changed', () => expect(diff([P('f', 'x')], [I('1')], [P('f', 'x')], [I('1')])).toEqual([]))
})
