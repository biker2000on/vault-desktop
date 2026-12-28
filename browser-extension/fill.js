// Runs inside the page, apart from the page's own scripts. `origin` is the website the login was matched with.
function fillPage(origin, login) {
  if (location.origin !== origin) return top === self ? { moved: true } : null
  const all = []
  const walk = (root) => { for (const el of root.querySelectorAll('*')) { if (el.matches('input')) all.push(el); if (el.shadowRoot) walk(el.shadowRoot) } }
  walk(document)
  const usable = all.filter((i) => { const b = i.getBoundingClientRect(), s = getComputedStyle(i); return !i.disabled && !i.readOnly && b.width > 8 && b.height > 8 && s.visibility !== 'hidden' && s.display !== 'none' && Number(s.opacity) > 0.05 })
  const about = (i) => [i.name, i.id, i.autocomplete, i.placeholder, i.getAttribute('aria-label'), ...[...(i.labels ?? [])].map((l) => l.textContent)].join(' ').toLowerCase()
  const text = usable.filter((i) => ['text', 'email', 'tel', 'number', ''].includes(i.getAttribute('type')?.toLowerCase() ?? ''))
  const auto = (i, v) => i.autocomplete.split(' ').includes(v)
  const isCode = (i) => auto(i, 'one-time-code') || /\b(otp|totp|2fa|mfa|one.?time|verification.?code|auth\w*.?code|security.?code)\b/.test(about(i).replace(/[_-]/g, ' '))
  const passwords = usable.filter((i) => i.type === 'password' && !auto(i, 'new-password') && !isCode(i))
  // two empty password fields side by side are for choosing a new one
  const password = passwords.length > 1 && !passwords.some((i) => auto(i, 'current-password')) && new Set(passwords.map((i) => i.form)).size === 1 && /new|confirm|repeat|again/.test(about(passwords[1])) && !/current|old/.test(about(passwords[0])) ? null : passwords.find((i) => auto(i, 'current-password')) ?? passwords[0]
  const names = text.filter((i) => !isCode(i))
  const before = password ? names.filter((i) => i.form === password.form && i.compareDocumentPosition(password) & 4) : []
  const user = names.find((i) => (!password || i.form === password.form) && (auto(i, 'username') || auto(i, 'email'))) ?? before.at(-1)
    ?? (password ? null : names.find((i) => (i.type === 'email' || /user|e-?mail|login|account/.test(about(i))) && !/search|newsletter|subscribe/.test(about(i) + (i.form?.action ?? ''))))
  const put = (i, v) => {
    i.focus()
    // frameworks replace `value`, and would miss a change made through theirs
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, v)
    for (const n of ['input', 'change']) i.dispatchEvent(new Event(n, { bubbles: true, composed: true }))
  }
  const filled = []
  if (user && login.username) { put(user, login.username); filled.push('username') }
  if (password && login.password) { put(password, login.password); filled.push('password') }
  const codes = login.code ? [...text, ...usable.filter((i) => i.type === 'password')].filter(isCode) : []
  if (codes.length === 1) { put(codes[0], login.code); filled.push('code') }
  else if (codes.length === login.code?.length && codes.every((i) => i.maxLength === 1)) { codes.forEach((i, n) => put(i, login.code[n])); filled.push('code') }
  return { filled }
}
