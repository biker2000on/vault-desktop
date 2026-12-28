import { mount } from 'svelte'
import '@fontsource-variable/archivo/index.css'
import './app.css'

// The small search box over other apps is a window of its own, with nothing else in it.
const label = (window as { __TAURI_INTERNALS__?: { metadata?: { currentWindow?: { label: string } } } }).__TAURI_INTERNALS__?.metadata?.currentWindow?.label
const { default: View } = label === 'quick' ? await import('./Quick.svelte') : await import('./App.svelte')
mount(View, { target: document.getElementById('app')! })
