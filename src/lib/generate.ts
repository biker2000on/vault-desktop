// Passwords, passphrases and usernames. Every random choice comes from the system's secure generator.
import { WORDS } from './words'

export interface PasswordOptions { length: number; upper: boolean; lower: boolean; digits: boolean; symbols: boolean; minDigits: number; minSymbols: number; clear: boolean }
export interface PhraseOptions { words: number; sep: string; caps: boolean; num: boolean }
export interface UserOptions { kind: 'word' | 'plus' | 'catchall' | 'alias'; caps: boolean; num: boolean; email: string; domain: string }
export const DEFAULTS = {
  password: { length: 20, upper: true, lower: true, digits: true, symbols: true, minDigits: 1, minSymbols: 1, clear: true } as PasswordOptions,
  phrase: { words: 6, sep: '-', caps: false, num: false } as PhraseOptions,
  user: { kind: 'word', caps: false, num: true, email: '', domain: '' } as UserOptions,
}
export const LENGTH = [5, 128] as const, PHRASE = [3, 20] as const, MIN = 9

/** An even choice from 0 to n - 1. Values that would make some choices likelier are thrown away. */
export const rand = (n: number) => { const lim = Math.floor(2 ** 32 / n) * n, b = new Uint32Array(1); do crypto.getRandomValues(b); while (b[0] >= lim); return b[0] % n }
const pick = <T>(l: ArrayLike<T>) => l[rand(l.length)]
const cap = (w: string) => w[0].toUpperCase() + w.slice(1)
const clamp = (n: number, [a, b]: readonly [number, number]) => Math.min(b, Math.max(a, Math.round(Number(n)) || a))
const LOWER = 'abcdefghijklmnopqrstuvwxyz', DIGITS = '0123456789'

/** The shortest password that has room for everything asked for. */
export const shortest = (o: PasswordOptions) => Math.max(LENGTH[0], +o.upper + +o.lower + (o.digits ? Math.max(1, clamp(o.minDigits, [0, MIN])) : 0) + (o.symbols ? Math.max(1, clamp(o.minSymbols, [0, MIN])) : 0))
export function password(o: PasswordOptions): string {
  const tidy = (s: string) => (o.clear ? s.replace(/[Il1O0o]/g, '') : s)
  const sets = ([[o.lower, LOWER, 1], [o.upper, LOWER.toUpperCase(), 1], [o.digits, DIGITS, o.minDigits], [o.symbols, '!@#$%^&*-_?', o.minSymbols]] as [boolean, string, number][]).filter((x) => x[0]).map(([, s, n]) => [tidy(s), Math.max(1, clamp(n, [0, MIN]))] as const)
  if (!sets.length) sets.push([tidy(LOWER), 1])
  const all = sets.map((x) => x[0]).join(''), out = sets.flatMap(([s, n]) => Array.from({ length: n }, () => pick(s)))
  const length = Math.max(clamp(o.length, LENGTH), shortest(o))
  while (out.length < length) out.push(pick(all))
  for (let i = out.length - 1; i > 0; i--) { const j = rand(i + 1); [out[i], out[j]] = [out[j], out[i]] }
  return out.join('')
}
export function phrase(o: PhraseOptions): string {
  const w = Array.from({ length: clamp(o.words, PHRASE) }, () => { const x = pick(WORDS); return o.caps ? cap(x) : x })
  if (o.num) w[rand(w.length)] += rand(10)
  return w.join(o.sep)
}
const tag = () => Array.from({ length: 8 }, () => pick(LOWER + DIGITS)).join('')
/** Empty when the address or domain it needs is missing. Aliases come from their service instead. */
export function username(o: UserOptions): string {
  if (o.kind === 'word') { const w = pick(WORDS).replace('-', ''); return (o.caps ? cap(w) : w) + (o.num ? String(rand(10000)).padStart(4, '0') : '') }
  if (o.kind === 'plus') { const m = o.email.trim().match(/^([^\s@+]+)(?:\+[^\s@]*)?@([^\s@]+\.[^\s@]+)$/); return m ? `${m[1]}+${tag()}@${m[2]}` : '' }
  if (o.kind === 'alias') return ''
  const d = o.domain.trim().replace(/^.*@/, ''); return /^[^\s@]+\.[^\s@]+$/.test(d) ? `${tag()}@${d}` : ''
}
