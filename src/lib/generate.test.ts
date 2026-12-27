import { expect, test } from 'vitest'
import { DEFAULTS, password, phrase, rand, shortest, username } from './generate'
import { WORDS } from './words'
const P = DEFAULTS.password, many = (f: () => void) => { for (let n = 0; n < 300; n++) f() }
const count = (s: string, r: RegExp) => s.match(r)?.length ?? 0

test('passwords keep their length and minimum counts', () => many(() => {
  const p = password({ ...P, length: 14, minDigits: 4, minSymbols: 3 })
  expect(p).toHaveLength(14); expect(count(p, /\d/g)).toBeGreaterThanOrEqual(4); expect(count(p, /[^\w]|_/g)).toBeGreaterThanOrEqual(3); expect(p).toMatch(/[a-z]/); expect(p).toMatch(/[A-Z]/); expect(p).not.toMatch(/[Il1O0o]/)
}))
test('the length goes from 5 to 128 and grows when the minimums need it', () => {
  expect(password({ ...P, length: 1 })).toHaveLength(5); expect(password({ ...P, length: 128 })).toHaveLength(128); expect(password({ ...P, length: 999 })).toHaveLength(128)
  const o = { ...P, length: 5, minDigits: 9, minSymbols: 9 }; expect(shortest(o)).toBe(20); expect(password(o)).toHaveLength(20)
})
test('only the chosen kinds are used', () => many(() => {
  expect(password({ ...P, upper: false, symbols: false, digits: false })).toMatch(/^[a-z]+$/); expect(password({ ...P, lower: false, upper: false, symbols: false, clear: false })).toMatch(/^\d+$/)
  expect(password({ ...P, lower: false, upper: false, symbols: false, digits: false })).toMatch(/^[a-z]+$/)
}))
test('passphrases use the whole list', () => many(() => {
  expect(new Set(WORDS).size).toBe(7776)
  const w = phrase({ words: 5, sep: ' ', caps: false, num: false }).split(' '); expect(w).toHaveLength(5); expect(w.every((x) => WORDS.includes(x))).toBe(true)
  const c = phrase({ words: 4, sep: '.', caps: true, num: true }); expect(c.split('.').every((x) => /^[A-Z]/.test(x))).toBe(true); expect(count(c, /\d/g)).toBe(1)
}))
test('usernames', () => {
  const u = DEFAULTS.user
  expect(username(u)).toMatch(/^[a-z]+\d{4}$/); expect(username({ ...u, caps: true, num: false })).toMatch(/^[A-Z][a-z]+$/)
  expect(username({ ...u, kind: 'plus', email: 'sam+old@example.com' })).toMatch(/^sam\+[a-z\d]{8}@example\.com$/); expect(username({ ...u, kind: 'plus', email: 'sam' })).toBe('')
  expect(username({ ...u, kind: 'catchall', domain: '@example.com' })).toMatch(/^[a-z\d]{8}@example\.com$/); expect(username({ ...u, kind: 'catchall' })).toBe('')
})
test('choices are even', () => { const n = [0, 0, 0]; for (let i = 0; i < 9000; i++) n[rand(3)]++; for (const x of n) expect(Math.abs(x - 3000)).toBeLessThan(300) })
