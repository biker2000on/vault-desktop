// Checks the built .exe through WebView2's debugging port. Usage: node tests/native.cjs [playwright module path]
const { chromium } = require(process.argv[2] || 'playwright')
const { spawn } = require('child_process'), fs = require('fs'), os = require('os'), path = require('path')
const web = fs.mkdtempSync(path.join(os.tmpdir(), 'vault-desktop-web-')) // keeps the user's own settings out of it
;(async () => {
  const app = spawn('src-tauri/target/release/vault-desktop.exe', { env: { ...process.env, WEBVIEW2_USER_DATA_FOLDER: web, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9333' } })
  let gone = false; app.on('exit', () => (gone = true))
  const wait = (ms) => new Promise((r) => setTimeout(r, ms))
  let b; for (let n = 0; n < 20 && !b; n++) { await wait(500); b = await chromium.connectOverCDP('http://127.0.0.1:9333').catch(() => null) }
  try {
    const p = b.contexts()[0].pages()[0]; p.setDefaultTimeout(5000)
    // Demo mode for this run only.
    await p.evaluate(() => { localStorage.setItem('vault-desktop-demo', '1'); location.reload() }); await p.getByText('Demo data').waitFor()
    await p.locator('#items').getByText('3D printer').click(); await p.getByRole('button', { name: 'Copy username' }).last().click()
    console.log('native copy:', await p.locator('.toast').innerText())
    const w = () => p.evaluate(() => outerWidth); const a = await w()
    await p.getByRole('button', { name: 'Maximize' }).click(); await wait(700); const m = await w()
    await p.getByRole('button', { name: 'Maximize' }).click(); await wait(700); console.log('maximize and back:', a, m, await w())
    await p.getByRole('button', { name: 'Minimize' }).click(); await wait(700); console.log('minimized:', await p.evaluate(() => window.__TAURI_INTERNALS__.invoke('plugin:window|is_minimized', { label: 'main' })))
    await p.getByRole('button', { name: 'Close window' }).dispatchEvent('click'); await wait(1500); console.log('closed to the tray, still running:', !gone, 'hidden:', !(await p.evaluate(() => window.__TAURI_INTERNALS__.invoke('plugin:window|is_visible', { label: 'main' }))))
    const again = spawn('src-tauri/target/release/vault-desktop.exe', { env: { ...process.env, WEBVIEW2_USER_DATA_FOLDER: web } }); await wait(2500); console.log('opened again: second copy ended:', again.exitCode !== null, 'window back:', await p.evaluate(() => window.__TAURI_INTERNALS__.invoke('plugin:window|is_visible', { label: 'main' }))); if (again.exitCode === null) again.kill()
    await p.evaluate(() => window.__TAURI_INTERNALS__.invoke('stay_in_tray', { on: false })); await p.getByRole('button', { name: 'Close window' }).dispatchEvent('click'); await wait(1500); console.log('closed for good with the setting off:', gone)
  } catch (e) { console.log('FAIL', e.message) } finally { if (!gone) app.kill(); await wait(800); fs.rmSync(web, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); process.exit() }
})()
