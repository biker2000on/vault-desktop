import { describe, expect, it } from 'vitest'
import { derive } from './types'
import { buildTree, planMove } from './places'
import { mark, parseQuery, score, type Doc } from './search'
import { totp } from './totp'
import { demo } from './demo'
import type { Place } from './types'

const P = (...paths: string[]): Place[] => paths.map((path, i) => ({ id: 'p' + i, kind: 'folder', owner: 'a', path }))
const doc = (o: Partial<Doc> = {}): Doc => ({ id: '1', type: 'login', name: 'Barn camera', user: 'admin', urls: 'barn.example.net', paths: ['Home/Network/Cameras'], vault: 'Personal', other: '', totp: false, fav: false, shared: false, ...o })
const hit = (q: string, d = doc()) => score(d, parseQuery(q)) > 0

describe('folder tree', () => {
  it('nests flat names and fills in missing parents', () => {
    const t = buildTree(P('Home/Network/Cameras', 'Home', 'Money'))
    expect(t.map((n) => n.name)).toEqual(['Home', 'Money'])
    expect(t[0].children[0]).toMatchObject({ name: 'Network', id: null })
    expect(t[0].children[0].children[0].id).toBe('p0')
  })
  it('renames every descendant, and not lookalikes', () => {
    const r = planMove(P('Home', 'Home/Net', 'Homestead', 'Home/Net/Cams'), 'Home', 'House')
    expect(r.changes.map((c) => c.to)).toEqual(['House', 'House/Net', 'House/Net/Cams'])
  })
  it('refuses moving into itself and name clashes', () => {
    expect(planMove(P('A', 'A/B'), 'A', 'A/B/A').error).toContain('inside itself')
    expect(planMove(P('A', 'B'), 'A', 'b').error).toContain('already exists')
  })
  it('allows a change of case only', () => { expect(planMove(P('home'), 'home', 'Home').changes).toHaveLength(1) })
})
describe('search', () => {
  it('needs every term, across fields', () => { expect(hit('barn admin')).toBe(true); expect(hit('barn root')).toBe(false) })
  it('finds what agents can use, by how it asks', () => {
    const a = doc({ agent: 'quiet' })
    for (const q of ['agent:yes', 'is:agent', 'agent:noask', 'agent:"don\'t ask"']) { expect(hit(q, a)).toBe(true); expect(hit(q)).toBe(false) }
    expect(hit('agent:hello', a)).toBe(false); expect(hit('agent:no', a)).toBe(false); expect(hit('agent:no')).toBe(true); expect(hit('agent:maybe', a)).toBe(false)
  })
  it('filters by place at folder boundaries', () => {
    expect(hit('in:home/network')).toBe(true); expect(hit('in:network')).toBe(true); expect(hit('in:work')).toBe(false)
    expect(hit('in:"home/network" type:login')).toBe(true); expect(hit('type:card')).toBe(false)
  })
  it('treats a pasted URL as text and ignores a half-typed filter', () => {
    expect(parseQuery('https://a.b').terms).toEqual(['https://a.b']); expect(parseQuery('type:').empty).toBe(true)
  })
  it('survives regex characters', () => { expect(hit('a(b[')).toBe(false); expect(mark('a.b', ['.'])).toHaveLength(3) })
  it('ranks name matches first', () => {
    const q = parseQuery('barn'); expect(score(doc(), q)).toBeGreaterThan(score(doc({ name: 'X' }), q))
  })
})
describe('one-time codes', () => {
  it('matches the RFC 6238 vector', async () => { expect(await totp('GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ', 59000)).toBe('287082') })
})
describe('demo vault', () => {
  const d = demo(1.8e12)
  it('is the promised size and points at real places', () => {
    expect(d.items.length).toBeGreaterThan(200)
    const ids = new Set(d.places.map((p) => p.id))
    for (const i of d.items) { if (i.folder) expect(ids.has(i.folder)).toBe(true); i.cols.forEach((c) => expect(ids.has(c)).toBe(true)) }
    expect(new Set(d.items.map((i) => i.id)).size).toBe(d.items.length)
  })
})

describe('values made from others', () => {
  it('builds the full name, address and expiry, and drops them when their parts go', () => {
    const i = derive({ type: 'identity' as const, data: { firstName: 'Sam', lastName: 'Hollis', address1: '1 Lane', city: 'Fairview', state: 'CO' } as Record<string, string> })
    expect([i.data.fullName, i.data.address]).toEqual(['Sam Hollis', '1 Lane\nFairview, CO'])
    expect(derive({ type: 'card' as const, data: { expires: '4/2030' } as Record<string, string> }).data).toEqual({})
  })
})
