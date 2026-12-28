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

// What someone typed into the page's sign-in, sign-up or change-password form. Must not use anything outside itself.
function readPage() {
  const all = []
  const walk = (root) => { for (const el of root.querySelectorAll('*')) { if (el.matches('input')) all.push(el); if (el.shadowRoot) walk(el.shadowRoot) } }
  walk(document)
  const seen = all.filter((i) => { const b = i.getBoundingClientRect(); return i.value && b.width > 8 && b.height > 8 })
  const about = (i) => [i.name, i.id, i.autocomplete, i.placeholder, i.getAttribute('aria-label'), ...[...(i.labels ?? [])].map((l) => l.textContent)].join(' ').toLowerCase()
  const code = /\b(otp|totp|2fa|mfa|one.?time|verification.?code|security.?code|cvc|cvv|pin)\b/
  // "show password" turns the field into a text field
  const secret = seen.filter((i) => (i.type === 'password' || /\b(current|new)-password\b/.test(i.autocomplete)) && !code.test(about(i).replace(/[_-]/g, ' ')) && !i.autocomplete.startsWith('cc-'))
  const last = secret.at(-1), same = secret.length > 1 && secret.filter((i) => i.value === last.value).length > 1
  // when a password is changed the old one comes first
  const pick = secret.find((i) => /new-password/.test(i.autocomplete)) ?? (same ? last : secret.find((i) => /\bnew/.test(about(i)))) ?? secret[0]
  const names = seen.filter((i) => ['text', 'email', 'tel', ''].includes(i.getAttribute('type')?.toLowerCase() ?? '') && !secret.includes(i) && !code.test(about(i)) && !/search|coupon|captcha/.test(about(i)))
  const mine = pick ? names.filter((i) => i.form === pick.form) : names
  const user = mine.find((i) => /username|email/.test(i.autocomplete)) ?? mine.find((i) => i.type === 'email' || /user|e-?mail|login/.test(about(i))) ?? (pick ? mine.filter((i) => i.compareDocumentPosition(pick) & 4).at(-1) : null)
  return { username: user?.value ?? '', password: pick?.value ?? '' }
}
