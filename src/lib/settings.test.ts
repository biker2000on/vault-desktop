import { expect, test } from 'vitest'
import { find, type Entry } from './settings'
const e = (section: string, name: string, words = '', place = 'General', row = false): Entry => ({ section, place, name, words, row })
const all = [e('look', 'Appearance', 'dark light'), e('look', 'Theme', '', 'Appearance', true), e('security', 'Lock all vaults when idle for', '', 'Security', true), e('agents', 'Agent access', 'claude mcp'), e('agents', 'Connect Claude Code', '', 'Agent access', true)]
const names = (q: string) => find(all, q).map((x) => x.name)
test('settings search: names first, then other words, then the section', () => {
  expect(names('claude')).toEqual(['Connect Claude Code', 'Agent access'])
  expect(names('dark')).toEqual(['Appearance'])
  expect(names('appear')).toEqual(['Appearance', 'Theme'])
})
test('settings search: every word counts, and nothing typed finds nothing', () => {
  expect(names('idle LOCK')).toEqual(['Lock all vaults when idle for'])
  expect(names('lock theme')).toEqual([])
  expect(names('  ')).toEqual([])
})
