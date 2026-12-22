import { pageHandoff } from './handoff.mjs'

const title = document.getElementById('title')
const url = document.getElementById('url')
const status = document.getElementById('status')
const send = document.getElementById('send')

async function displayPage() {
  try {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true })
    const page = pageHandoff(tab)
    if (!page) {
      status.textContent = 'Open an HTTP or HTTPS page and try again.'
      return
    }
    title.textContent = page.title
    title.hidden = !page.title
    url.textContent = page.url
    url.hidden = false
    status.textContent = 'Homebase will open a review before saving this page.'
    send.href = page.href
    send.hidden = false
  } catch {
    status.textContent = 'The current tab is unavailable. Reopen the extension to try again.'
  }
}

void displayPage()
