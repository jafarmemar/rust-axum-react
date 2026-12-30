import { test, expect } from '@playwright/test'

test('partial navigation preserves layout, metadata and history across a live island', async ({ page }) => {
  const requests = []
  const errors = []
  page.on('pageerror', error => errors.push(error.message))
  page.on('request', request => requests.push(request))
  await page.goto('/')
  await page.locator('header').evaluate(el => { el.dataset.original = 'yes' })
  expect(requests.some(req => /jsx-runtime|counter-|apps-/i.test(req.url()))).toBe(false)
  const fragment = page.waitForResponse(r => r.url().endsWith('/products/example-product'))
  await page.getByText('Try a React island').click()
  const response = await fragment
  expect(response.request().headers()['hx-request']).toBe('true')
  expect(await response.text()).not.toContain('<head>')
  await expect(page).toHaveTitle('Signal module · Strata')
  await expect(page.locator('link[rel="canonical"]')).toHaveAttribute('href', page.url())
  await expect(page.locator('meta[property="og:title"]')).toHaveAttribute('content', 'Signal module · Strata')
  await expect(page.locator('meta[name=description]')).toHaveAttribute('content', /Signal module/)
  await expect(page.locator('[aria-current=page]')).toHaveText('Products')
  await page.getByRole('button', { name: 'Increase' }).click()
  await expect(page.locator('output')).toHaveText('2')
  await page.getByText('All products').click()
  await expect(page.locator('h1')).toHaveText('Products')
  await expect(page.locator('output')).toHaveCount(0)
  const restore = page.waitForRequest(r => r.headers()['hx-history-restore-request'] === 'true')
  await page.goBack()
  expect((await restore).headers()['hx-request']).toBeUndefined()
  await expect(page.locator('output')).toHaveText('1')
  await expect(page.locator('header')).toHaveAttribute('data-original', 'yes')
  await page.goForward()
  await expect(page.locator('h1')).toHaveText('Products')
  await expect(page).toHaveTitle('Products · Strata')
  await expect(page.locator('meta[property="og:url"]')).toHaveAttribute('content', page.url())
  await expect(page.locator('header')).toHaveAttribute('data-original', 'yes')
  await page.reload()
  await expect(page.locator('h1')).toHaveText('Products')
  expect(errors).toEqual([])
})

test('per-tag overrides, defaults and noindex follow history without duplicates', async ({ page }) => {
  const robots = page.locator('meta[name=robots]')
  await page.goto('/live')
  await expect(robots).toHaveAttribute('content', 'noindex')
  await page.getByText('Journal').click()
  await expect(page).toHaveTitle('One template, a million pages · Strata')
  await expect(robots).toHaveAttribute('content', 'index,follow')
  await expect(page.locator('meta[property="og:type"]')).toHaveAttribute('content', 'article')
  await expect(page.locator('meta[name="author"]')).toHaveCount(1)
  await page.getByText('About', { exact: true }).click()
  await expect(page).toHaveTitle('About · Strata')
  await expect(page.locator('meta[name="author"]')).toHaveCount(0)
  await page.goBack()
  await expect(page.locator('meta[name="author"]')).toHaveCount(1)
  await page.goBack()
  await expect(robots).toHaveAttribute('content', 'noindex')
  await page.getByText('Overview').click()
  await expect(page).toHaveTitle('Strata')
  await expect(robots).toHaveAttribute('content', 'index,follow')
})

test('page language and direction override template defaults and reset on history restore', async ({ page }) => {
  const html = page.locator('html')
  await page.goto('/blog/on-demand')
  await expect(html).toHaveAttribute('lang', 'en-US')
  await expect(html).toHaveAttribute('dir', 'ltr')
  await page.getByText('مقالهٔ فارسی').click()
  await expect(html).toHaveAttribute('lang', 'fa-IR')
  await expect(html).toHaveAttribute('dir', 'rtl')
  await expect(page.locator('h1')).toHaveCSS('direction', 'rtl')
  await page.getByText('Overview').click()
  await expect(page).toHaveTitle('Strata')
  expect(await html.getAttribute('lang')).toBeNull()
  expect(await html.getAttribute('dir')).toBeNull()
  await page.goBack()
  await expect(html).toHaveAttribute('dir', 'rtl')
  await page.reload()
  await expect(html).toHaveAttribute('lang', 'fa-IR')
  await page.getByText('English version').click()
  await expect(html).toHaveAttribute('dir', 'ltr')
})

test('an aborted lazy mount cannot attach to a later page', async ({ page }) => {
  let resume
  const pause = new Promise(resolve => { resume = resolve })
  await page.route(/\/counter[-.].*js/i, async route => {
    await pause
    await route.continue()
  })
  const lazy = page.waitForRequest(/\/counter[-.].*js/i)
  await page.goto('/products/example-product', { waitUntil: 'domcontentloaded' })
  await lazy
  await page.getByText('About', { exact: true }).click()
  await expect(page.locator('h1')).toHaveText('How it works')
  resume()
  await page.getByText('product counter').click()
  await expect(page.locator('output')).toHaveCount(1)
  await page.evaluate(() => {
    document.dispatchEvent(new CustomEvent('htmx:historyRestore'))
    document.dispatchEvent(new CustomEvent('htmx:historyRestore'))
  })
  await page.getByText('+', { exact: true }).click()
  await expect(page.locator('output')).toHaveText('2')
})

test('navigation failure keeps the old document and clears the busy state', async ({ page }) => {
  await page.goto('/')
  let resume
  const pause = new Promise(resolve => { resume = resolve })
  await page.route('**/about', async route => {
    await pause
    await route.fulfill({ status: 503, body: 'Unavailable' })
  })
  await page.locator('nav a[href="/about"]').click()
  await expect(page.locator('main')).toHaveAttribute('aria-busy', 'true')
  resume()
  await expect(page.getByRole('alert')).toBeVisible()
  await expect(page.locator('main')).not.toHaveAttribute('aria-busy', 'true')
  await expect(page).toHaveTitle('Strata')
  await page.getByText('Journal').click()
  await expect(page.getByRole('alert')).toBeHidden()
  await expect(page.locator('h1')).toContainText('One template')
})

test('live island echoes plain text and closes its socket when removed', async ({ page }) => {
  const open = page.waitForEvent('websocket', ws => ws.url().endsWith('/ws'))
  await page.goto('/live')
  const socket = await open
  await expect(page.getByText('Connected', { exact: true })).toBeVisible()
  await page.getByLabel('Message').fill('<b>echo</b>')
  await page.getByText('Send', { exact: true }).click()
  await expect(page.locator('output')).toHaveText('<b>echo</b>')
  const closed = socket.waitForEvent('close', { timeout: 3000 })
  await page.getByText('Overview').click()
  await closed
  await expect(page.locator('[data-island]')).toHaveCount(0)
})

for (const family of ['admin', 'account']) {
  test(`${family} deep link, API, refresh and router history`, async ({ page }) => {
    await page.goto(`/${family}/settings`)
    await expect(page.getByText('Site settings')).toBeVisible()
    await expect(page).toHaveTitle(/^Settings · /)
    await expect(page.locator('meta[name=robots]')).toHaveAttribute('content', 'noindex')
    await page.reload()
    await expect(page.getByText(/Product label/)).toBeVisible()
    await page.locator('#app').evaluate(el => { el.dataset.original = 'yes' })
    await page.getByText('Overview').click()
    await expect(page).toHaveTitle(/^(Admin|Account) · Strata$/)
    await expect(page.locator('link[rel="canonical"]')).toHaveAttribute('href', page.url())
    await page.getByRole('button', { name: 'Increase' }).click()
    await expect(page.locator('output')).toHaveText(family === 'admin' ? '4' : '2')
    await page.goBack()
    await expect(page.locator('#app')).toHaveAttribute('data-original', 'yes')
    await expect(page.getByText('Site settings')).toBeVisible()
    await page.getByText('Back to site').click()
    await expect(page).toHaveTitle('Strata')
  })
}

test('React displays both the loading and error state for a failed API call', async ({ page }) => {
  let resume
  const pause = new Promise(resolve => { resume = resolve })
  await page.route('**/api/settings', async route => {
    await pause
    await route.fulfill({ status: 503 })
  })
  await page.goto('/account/settings')
  await expect(page.getByText('Loading settings…')).toBeVisible()
  resume()
  await expect(page.getByRole('alert')).toContainText('Could not load')
})

test('SSR links and content work without JavaScript on mobile', async ({ browser, baseURL }) => {
  const page = await browser.newPage({ baseURL, javaScriptEnabled: false, viewport: { width: 360, height: 800 } })
  try {
    await page.goto('/')
    await page.getByText('Try a React island').click()
    await expect(page.locator('h1')).toHaveText('Signal module')
    await expect(page.locator('noscript')).toBeVisible()
    expect(await page.locator('noscript').innerText()).toContain('Enable JavaScript')
    await page.getByText('All products').click()
    await page.getByText('Open module 1,000,000').click()
    await expect(page.locator('h1')).toHaveText('Module 1000000')
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(360)
  } finally { await page.close() }
})
