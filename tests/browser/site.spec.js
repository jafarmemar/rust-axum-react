import { test, expect } from './signed-in.js'

test('partial navigation preserves layout, metadata and history across a live island', async ({ page }) => {
  const requests = []
  const errors = []
  page.on('pageerror', error => errors.push(error.message))
  page.on('request', request => requests.push(request))
  await page.goto('/')
  await page.locator('header').evaluate(el => { el.dataset.original = 'yes' })
  expect(requests.some(req => /jsx-runtime|counter-|main[-.]/i.test(req.url()))).toBe(false)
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

test('the live HTML page swaps in and releases its sockets on workspace entry', async ({ page }) => {
  const sockets = []
  // Vite uses a separate socket for development updates.
  page.on('websocket', ws => { if (new URL(ws.url()).pathname.startsWith('/ws')) sockets.push(ws) })
  await page.goto('/about')
  await page.locator('header').evaluate(el => { el.dataset.original = 'yes' })
  expect(sockets).toHaveLength(0)
  const live = page.waitForRequest(r => r.url().endsWith('/live'))
  await page.getByText('WebSocket demo').click()
  expect((await live).headers()['hx-request']).toBe('true')
  await expect(page.locator('[data-price]')).toHaveText(/^\$\d+\.\d\d$/)
  await expect(page.getByLabel('My quantity')).toHaveText('1')
  expect(sockets.map(ws => new URL(ws.url()).pathname).sort()).toEqual(['/ws/private', '/ws/public'])
  await page.getByText('Test a WebSocket echo').click()
  await expect(page.getByText('Connected', { exact: true })).toBeVisible()
  await page.getByLabel('Message').fill('<b>echo</b>')
  await page.getByText('Send', { exact: true }).click()
  await expect(page.locator('[data-island=echo] output')).toHaveText('<b>echo</b>')
  const closed = Promise.all(sockets.map(ws => ws.waitForEvent('close', { timeout: 3000 })))
  await page.getByRole('link', { name: 'Workspace', exact: true }).click()
  await closed
  await expect(page.locator('h1')).toHaveText('Admin workspace')
  await page.getByText('Back to site').click()
  await expect(page.locator('[data-island]')).toHaveCount(0)
  await expect(page.locator('header')).toHaveAttribute('data-original', 'yes')
  expect(sockets).toHaveLength(3)
})

test('public price streams to everyone, quantities follow only the same browser session', async ({ page, context, browser, baseURL }) => {
  const second = await context.newPage()
  const other = await browser.newPage({ baseURL, viewport: { width: 360, height: 800 } })
  try {
    await page.goto('/live')
    await expect(page.getByLabel('My quantity')).toHaveText('1')
    expect(await page.evaluate(() => document.cookie)).not.toContain('strata_live')
    await Promise.all([second.goto('/live'), other.goto('/live')])
    for (const tab of [second, other]) await expect(tab.getByLabel('My quantity')).toHaveText('1')
    const price = await page.locator('[data-price]').textContent()
    await page.getByRole('button', { name: 'Add one' }).click()
    for (const tab of [page, second]) await expect(tab.getByLabel('My quantity')).toHaveText('2')
    await other.getByRole('button', { name: 'Remove one' }).click()
    await expect(other.getByLabel('My quantity')).toHaveText('0')
    await expect(page.locator('[data-price]')).not.toHaveText(price)
    await expect.poll(async () => new Set(await Promise.all(
      [page, second, other].map(tab => tab.locator('[data-price]').textContent())
    )).size).toBe(1)
    expect(await other.evaluate(() => document.documentElement.scrollWidth)).toBe(360)
    await second.reload()
    await expect(second.getByLabel('My quantity')).toHaveText('2')
    await expect(page.getByLabel('My quantity')).toHaveText('2')
  } finally {
    await Promise.all([second.close(), other.close()])
  }
})

test('slug metadata can override the title independently of the visible heading', async ({ page }) => {
  await page.goto('/about')
  await page.getByText('journal link').click()
  await expect(page).toHaveTitle('How internal links work · Strata')
  await expect(page.locator('h1')).toHaveText('Following a link')
  await expect(page.locator('meta[property="og:title"]')).toHaveAttribute('content', await page.title())
  await page.getByText('Next article').click()
  await expect(page).toHaveTitle('One template, a million pages · Strata')
  await page.goBack()
  await expect(page).toHaveTitle('How internal links work · Strata')
  await page.goto('/products/module-42')
  await expect(page).toHaveTitle('Module 42 specifications · Strata')
  await expect(page.locator('h1')).toHaveText('Module 42')
})

test('article, admin, account and public history share one document without preloading', async ({ page }) => {
  const requests = []
  const errors = []
  page.on('pageerror', err => errors.push(err.message))
  page.on('console', msg => {
    if (msg.type() === 'error' || /basename/.test(msg.text())) errors.push(msg.text())
  })
  page.on('request', request => requests.push(request))
  await page.goto('/blog/fa')
  await page.locator('header').evaluate(el => { el.dataset.original = 'yes' })
  const entry = page.getByRole('link', { name: 'Workspace', exact: true })
  await entry.hover()
  await entry.focus()
  await expect(page.locator('link[rel~=preload], link[rel~=modulepreload], link[rel~=prefetch]')).toHaveCount(0)
  const workspaceScript = /\/(?:assets\/main-|frontend\/apps\/main\.)/
  expect(requests.some(r => workspaceScript.test(r.url()) || /\/(admin|account|api)\b|jsx-runtime/.test(r.url()))).toBe(false)
  const enter = page.waitForResponse(r => r.url().endsWith('/admin'))
  await entry.press('Enter')
  const reply = await enter
  expect(reply.request().headers()['hx-request']).toBe('true')
  expect(await reply.text()).not.toContain('<head>')
  await expect(page.locator('h1')).toHaveText('Admin workspace')
  expect(requests.some(r => workspaceScript.test(r.url()))).toBe(true)
  await expect(page.locator('html[lang], html[dir], meta[name=author]')).toHaveCount(0)
  await expect(page.locator('meta[name=robots]')).toHaveAttribute('content', 'noindex')
  await page.locator('#app').evaluate(el => { el.dataset.original = 'yes' })
  await page.getByRole('link', { name: 'Settings' }).click()
  await expect(page.getByText('Site settings')).toBeVisible()
  await expect(page).toHaveTitle('Settings · Admin · Strata')
  const routerEntry = await page.evaluate(() => history.state)
  await page.goBack()
  await expect(page.locator('output')).toHaveText('3')
  await page.goForward()
  await expect(page.getByText('Site settings')).toBeVisible()
  await expect(page.locator('#app')).toHaveAttribute('data-original', 'yes')
  expect(await page.evaluate(() => history.state)).toEqual(routerEntry)
  expect(requests.filter(r => /\/admin(\/settings)?$/.test(r.url()))).toHaveLength(1)
  await page.getByText('Switch to account').click()
  await expect(page.locator('h1')).toHaveText('Account workspace')
  await expect(page.locator('output')).toHaveText('1')
  await page.getByText('Back to site').click()
  await expect(page).toHaveTitle('Strata')
  await expect(page.locator('meta[name=robots]')).toHaveAttribute('content', 'index,follow')
  await page.goBack()
  await expect(page.locator('h1')).toHaveText('Account workspace')
  await page.goBack()
  await expect(page.getByText('Site settings')).toBeVisible()
  await expect(page).toHaveTitle('Settings · Admin · Strata')
  expect(await page.evaluate(() => history.state)).toEqual(routerEntry)
  await expect(page.locator('link[rel=canonical]')).toHaveAttribute('href', page.url())
  await page.goBack()
  await expect(page.locator('output')).toHaveText('3')
  await page.goBack()
  await expect(page.locator('html')).toHaveAttribute('dir', 'rtl')
  await expect(page.locator('html')).toHaveAttribute('lang', 'fa-IR')
  await expect(page.locator('meta[name=author]')).toHaveCount(1)
  await expect(page.locator('h1')).toHaveText('یک قالب برای یک میلیون صفحه')
  await page.evaluate(() => history.go(2))
  await expect(page.getByText('Site settings')).toBeVisible()
  await expect(page.locator('header')).toHaveAttribute('data-original', 'yes')
  expect(requests.filter(r => r.isNavigationRequest())).toHaveLength(1)
  expect(requests.filter(r => r.url().endsWith('/api/settings')).every(r => !r.headers()['hx-request'])).toBe(true)
  expect(errors).toEqual([])
})

test('a late workspace module cannot replace the next page', async ({ page }) => {
  const script = /\/(?:assets\/main-|frontend\/apps\/main\.)/
  let resume
  const pause = new Promise(resolve => { resume = resolve })
  await page.route(script, async route => {
    await pause
    await route.continue()
  })
  await page.goto('/about')
  const requested = page.waitForRequest(script)
  await page.getByText('account workspace').click()
  await requested
  await expect(page.getByRole('status')).toContainText('Loading workspace')
  await page.getByText('Back to site').click()
  await expect(page).toHaveTitle('Strata')
  resume()
  await page.getByRole('link', { name: 'Workspace', exact: true }).click()
  await expect(page.locator('h1')).toHaveText('Admin workspace')
  await expect(page.locator('#app')).toHaveCount(1)
  await expect(page.locator('output')).toHaveText('3')
})

test('transport, download, external and modified links keep native click handling', async ({ page }) => {
  await page.goto('/about')
  const intercepted = await page.evaluate(() => {
    const cases = [
      ['/ws'], ['/ws/events'], ['/api'], ['/api/products?q=1'], ['/assets/site.js'],
      ['#content'], ['https://example.org/'], ['http://127.0.0.1:1234/about'],
      ['/admin', { target: '_blank' }], ['/account', { download: 'file' }],
      ['/live', {}, { ctrlKey: true }], ['/admin', {}, { shiftKey: true }],
      ['/about', {}, { metaKey: true }], ['/account', {}, { button: 1 }],
    ]
    return cases.filter(([href, attrs, options]) => {
      const link = Object.assign(document.createElement('a'), { href }, attrs)
      document.body.append(link)
      let claimed
      // Observe after the site listener, then suppress the actual download or navigation.
      document.addEventListener('click', event => {
        claimed = event.defaultPrevented
        event.preventDefault()
      }, { once: true })
      link.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, ...options }))
      link.remove()
      return claimed
    })
  })
  expect(intercepted).toEqual([])
})

test('ordinary HTML anchors in content swap, JSON links still open natively', async ({ page }) => {
  await page.goto('/')
  await page.locator('main').evaluate(el => { el.dataset.original = 'yes' })
  await page.getByText('Client routing').click()
  await expect(page.locator('h1')).toHaveText('Account workspace')
  await page.getByText('Back to site').click()
  await page.getByText('How it works').click()
  await page.getByText('account workspace').click()
  await expect(page.locator('h1')).toHaveText('Account workspace')
  await page.goBack()
  await expect(page.locator('main')).toHaveAttribute('data-original', 'yes')
  const api = page.waitForRequest(r => r.url().endsWith('/api/products'))
  await page.getByText('JSON catalogue').click()
  const request = await api
  expect(request.isNavigationRequest()).toBe(true)
  expect(request.headers()['hx-request']).toBeUndefined()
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
    await page.getByRole('link', { name: 'Overview', exact: true }).click()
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
