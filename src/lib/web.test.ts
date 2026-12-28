import { expect, test } from 'vitest'
import { webUrl } from './web'
test('saved websites become addresses a browser can open', () => {
  for (const [a, b] of [
    ['https://a.example/x?y=1#z', 'https://a.example/x?y=1#z'], ['HTTP://A.example', 'http://a.example/'], [' a.example/login ', 'https://a.example/login'],
    ['192.168.1.1', 'http://192.168.1.1/'], ['192.168.1.1:8443/ui', 'http://192.168.1.1:8443/ui'], ['localhost:3000', 'http://localhost:3000/'], ['nas.local', 'http://nas.local/'], ['http://nas', 'http://nas/'],
  ]) expect(webUrl(a), a).toBe(b)
})
test('anything else is not opened', () => {
  for (const a of ['', 'Facebook', 'androidapp://com.example', 'file:///C:/x.exe', 'javascript:alert(1)', 'mailto:a@b.example', 'ms-settings:x', 'C:\\x.exe', '\\\\host\\x', '^https://.*\\.example$', 'https://*.example', 'https://a.example/" --x', 'https://me:pw@a.example', 'https://', 'a b.example'])
    expect(webUrl(a), a).toBeNull()
})
