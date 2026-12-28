import { beforeAll, expect, test, vi } from 'vitest'
beforeAll(() => { vi.stubGlobal('window', {}) })
test('ids stay unique when two accounts share an organization', async () => {
  const { toVault } = await import('./live')
  const item = { id: 'i', type: 'login' as const, name: 'n', data: {}, uris: [], notes: '', fields: [], folder: null, org: 'o', cols: ['c'], fav: false, created: '2026-01-01T00:00:00Z', changed: 'bad', deleted: null, history: [] }
  const v = { orgs: [], places: [{ id: 'c', kind: 'col' as const, owner: 'o', path: 'A/B', readOnly: false }], items: [item], sends: [], premium: false }
  const [a, b] = [toVault('1', v), toVault('2', v)]
  expect(a.items[0].id).not.toBe(b.items[0].id)
  expect(a.items[0].cols[0]).toBe(a.places[0].id)
  expect(a.places[0].owner).toBe(a.orgs[0].id)
  expect(a.orgs[0].name).toBe('Unknown organization')
  expect(a.items[0].created).toBe(Date.UTC(2026, 0, 1)); expect(a.items[0].changed).toBe(0)
})
