import type { ItemType } from './types'

/** Only what may be searched. Hidden values never enter a Doc. */
export interface Doc {
  id: string; type: ItemType; name: string; user: string; urls: string
  paths: string[]; vault: string; other: string
  totp: boolean; fav: boolean; shared: boolean
  /** How agents get to use it, if they can. */
  agent?: 'hello' | 'click' | 'quiet'
}
const KEYS = ['in', 'type', 'user', 'url', 'vault', 'has', 'is', 'agent'] as const
type Key = (typeof KEYS)[number]
export interface Query { terms: string[]; filters: { key: Key; value: string }[]; empty: boolean }

export function parseQuery(raw: string): Query {
  const terms: string[] = [], filters: Query['filters'] = []
  for (const m of raw.toLowerCase().matchAll(/([a-z]+):"([^"]*)"?|([a-z]+):(\S*)|"([^"]*)"?|(\S+)/g)) {
    const key = m[1] ?? m[3]
    if (key && (KEYS as readonly string[]).includes(key)) {
      const value = (m[2] ?? m[4] ?? '').trim()
      if (value) filters.push({ key: key as Key, value })
    } else {
      const t = (m[5] ?? m[0]).replace(/"/g, '').trim()
      if (t) terms.push(t)
    }
  }
  return { terms, filters, empty: !terms.length && !filters.length }
}

const AGENT: Record<string, Doc['agent'] | 'any' | 'none'> = { yes: 'any', any: 'any', no: 'none', none: 'none', hello: 'hello', click: 'click', noask: 'quiet', quiet: 'quiet', "don't ask": 'quiet' }
function passes(d: Doc, key: Key, v: string): boolean {
  switch (key) {
    case 'in': return d.paths.some((p) => ('/' + p.toLowerCase()).includes('/' + v.replace(/^\/+/, '')))
    case 'type': return d.type.startsWith(v) || (v.startsWith('key') && d.type === 'ssh')
    case 'user': return d.user.toLowerCase().includes(v)
    case 'url': return d.urls.toLowerCase().includes(v)
    case 'vault': return d.vault.toLowerCase().includes(v)
    case 'has': return (v === 'totp' || v === 'code') && d.totp
    case 'is': return (v.startsWith('fav') && d.fav) || (v === 'shared' && d.shared) || (v.startsWith('agent') && !!d.agent)
    case 'agent': return AGENT[v] === undefined ? false : AGENT[v] === 'any' ? !!d.agent : AGENT[v] === 'none' ? !d.agent : d.agent === AGENT[v]
  }
}

function termScore(d: Doc, t: string): number {
  const n = d.name.toLowerCase()
  if (n === t) return 100
  if (n.startsWith(t)) return 80
  if (new RegExp('(^|[^a-z0-9])' + t.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).test(n)) return 60
  if (n.includes(t)) return 40
  if (d.user.toLowerCase().includes(t)) return 25
  if (d.urls.toLowerCase().includes(t)) return 22
  if (d.paths.some((p) => p.toLowerCase().includes(t))) return 12
  if (d.other.toLowerCase().includes(t)) return 6
  return 0
}

/** 0 means no match. Every term and every filter must match. */
export function score(d: Doc, q: Query): number {
  for (const f of q.filters) if (!passes(d, f.key, f.value)) return 0
  let sum = 1
  for (const t of q.terms) { const s = termScore(d, t); if (!s) return 0; sum += s }
  return sum + (d.fav ? 3 : 0)
}

/** Splits text into plain and matched parts for highlighting. */
export function mark(text: string, terms: string[]): { t: string; hit: boolean }[] {
  const ts = terms.filter(Boolean).sort((a, b) => b.length - a.length)
  if (!ts.length) return [{ t: text, hit: false }]
  const re = new RegExp('(' + ts.map((t) => t.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|') + ')', 'gi')
  return text.split(re).filter(Boolean).map((t) => ({ t, hit: ts.includes(t.toLowerCase()) }))
}
