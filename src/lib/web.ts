/** The address a browser can open for a saved website, or null. Items can also hold app ids, patterns and bare names. */
export function webUrl(saved: string): string | null {
  const t = saved.trim()
  if (!t || /[\s"'<>\\^`{|}*]/.test(t)) return null
  if (/^https?:\/\//i.test(t)) return parse(t)
  if (t.includes('://') || /^[a-z][a-z\d+.-]*:(?!\d+(?:[/?#]|$))/i.test(t)) return null
  const u = parse('http://' + t)
  if (!u) return null
  const host = new URL(u).hostname, local = host === 'localhost' || host.startsWith('[') || /^[\d.]+$/.test(host) || /\.(local|lan|home|internal)$/.test(host)
  if (!local && !host.includes('.')) return null
  // Routers and other things at home rarely have a certificate.
  return local || new URL(u).port ? u : parse('https://' + t)
}
function parse(t: string) { try { const u = new URL(t); return u.hostname && !u.username && !u.password ? u.href : null } catch { return null } }
