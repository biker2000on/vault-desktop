const ALPHA = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'
export function base32(s: string): Uint8Array<ArrayBuffer> {
  let bits = 0, val = 0
  const out: number[] = []
  for (const c of s.toUpperCase().replace(/[\s=-]/g, '')) {
    const i = ALPHA.indexOf(c)
    if (i < 0) throw new Error('Not a valid authenticator key')
    val = (val << 5) | i; bits += 5
    if (bits >= 8) { bits -= 8; out.push((val >> bits) & 255); val &= (1 << bits) - 1 }
  }
  return new Uint8Array(out)
}
/** RFC 6238, SHA-1, 6 digits, 30 seconds. */
export async function totp(secret: string, now = Date.now()): Promise<string> {
  const key = await crypto.subtle.importKey('raw', base32(secret), { name: 'HMAC', hash: 'SHA-1' }, false, ['sign'])
  const msg = new DataView(new ArrayBuffer(8))
  msg.setUint32(4, Math.floor(now / 30000))
  const h = new Uint8Array(await crypto.subtle.sign('HMAC', key, msg.buffer))
  const o = h[19] & 15
  const n = ((h[o] & 127) << 24) | (h[o + 1] << 16) | (h[o + 2] << 8) | h[o + 3]
  return String(n % 1e6).padStart(6, '0')
}
