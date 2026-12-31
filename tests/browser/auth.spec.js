import { test, expect, request } from '@playwright/test'

const password = process.env.PLAYWRIGHT_SAMPLE_PASSWORD
const csrfHeaders = (Origin, token) => ({ Origin, 'X-CSRF-Token': token })
async function login(client, origin, username) {
  const challenge = await client.get('/api/auth/csrf')
  const { csrf } = await challenge.json()
  const response = await client.post('/api/auth/login', {
    headers: csrfHeaders(origin, csrf), data: { username, password },
  })
  expect(response.status()).toBe(200)
  const me = await client.get('/api/auth/me')
  expect(me.headers()['cache-control']).toBe('no-store')
  const user = await me.json()
  expect(user.username).toBe(username)
  expect(user.csrf).toBe((await response.json()).csrf)
  return user
}

test('complete journey from SSR to React, HTMX login, private data, socket, files, lazy feed and logout', async ({ page, context, baseURL }) => {
  const client = context.request
  await page.goto('/')
  await page.evaluate(() => { window.initialPage = document })
  await expect(page.locator('link[rel=canonical]')).toHaveAttribute('href', baseURL + '/')
  await page.getByText('Explore the public workspace').click()
  await expect(page.locator('output')).toHaveText('1')
  await page.getByText('Back to site').click()
  await page.getByRole('link', { name: 'Workspace', exact: true }).click()
  await expect(page).toHaveURL(/\/login\?next=/)
  await page.getByLabel('Username').fill('operator')
  await page.getByLabel('Password').fill(password)
  const form = page.waitForRequest(r => r.method() === 'POST' && r.url().endsWith('/login'))
  await page.getByRole('button', { name: 'Sign in' }).click()
  expect((await form).headers()['x-csrf-token']).toBeTruthy()
  await expect(page).toHaveURL(baseURL + '/admin')
  await expect(page.getByText('operator')).toBeVisible()
  expect(await page.evaluate(() => window.initialPage === document)).toBe(true)
  const cookie = (await context.cookies()).find(c => c.name.endsWith('strata_session'))
  expect(cookie).toMatchObject({ httpOnly: true, secure: baseURL.startsWith('https:'), sameSite: 'Lax', path: '/' })
  if (cookie.secure) expect(cookie.name).toMatch(/^__Host-/)
  expect(await page.evaluate(() => document.cookie)).not.toContain('strata_session')
  expect((await client.get('/api/admin/users')).status()).toBe(200)
  const connected = await page.evaluate(() => new Promise(resolve => {
    const ws = new WebSocket('/ws/account')
    ws.onmessage = event => resolve(JSON.parse(event.data).username)
    ws.onerror = () => resolve('failed')
    ws.onclose = event => { window.closedCode = event.code }
    window.accountSocket = ws
  }))
  expect(connected).toBe('operator')
  await page.getByRole('link', { name: 'Files', exact: true }).click()
  const token = process.env.PLAYWRIGHT_FILE_TOKEN
  await page.getByLabel('Transfer token').fill(token)
  const files = ['first', 'second'].map(name => ({
    name, mimeType: 'application/octet-stream', buffer: Buffer.from('abcdefghij'),
  }))
  const headers = { Authorization: 'Bearer ' + token }
  for (const batch of [files.slice(0, 1), files]) {
    await page.getByLabel('Files to upload').setInputFiles(batch)
    const result = page.waitForResponse(r => r.url().endsWith('/api/files'))
    await page.getByRole('button', { name: 'Upload', exact: true }).click()
    const response = await result
    expect(response.status()).toBe(201)
    const items = await response.json()
    expect(items).toHaveLength(batch.length)
    for (const item of items) {
      const file = '/api/files/' + item.id
      const head = await client.head(file, { headers })
      expect(head.headers()['content-length']).toBe('10')
      expect(head.headers()['content-disposition']).toContain('attachment')
      const range = await client.get(file, { headers: { ...headers, Range: 'bytes=3-5' } })
      expect(range.status()).toBe(206)
      expect(await range.text()).toBe('def')
      expect((await client.get(file, { headers: { ...headers, Range: 'bytes=15-' } })).status()).toBe(416)
      expect(await (await client.get(file, { headers })).text()).toBe('abcdefghij')
      expect((await client.delete(file, { headers })).ok()).toBeTruthy()
    }
  }
  await page.getByText('Back to site').click()
  await page.locator('[data-nav=products]').click()
  await expect(page.locator('.card')).toHaveCount(18)
  await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight))
  await expect(page.locator('.card')).toHaveCount(36)
  await client.get('/api/settings')
  expect((await client.get('/api/settings')).headers()['x-cache']).toBe('HIT')
  await page.getByRole('link', { name: 'Workspace', exact: true }).click()
  await page.getByRole('button', { name: 'Sign out' }).click()
  await expect(page).toHaveURL(baseURL + '/')
  await expect.poll(() => page.evaluate(() => window.closedCode)).toBe(1008)
  expect((await client.get('/api/auth/me')).status()).toBe(401)
  expect((await client.get('/admin', { maxRedirects: 0 })).status()).toBe(303)
  await page.goBack()
  await expect(page.locator('h1')).toHaveText('Sign in')
  await expect(page).toHaveURL(/\/login\?next=/)
  expect(await page.evaluate(() => window.initialPage === document)).toBe(true)
  const storage = await page.evaluate(() => JSON.stringify([localStorage, sessionStorage]))
  expect([password, token, cookie.value].some(secret => storage.includes(secret))).toBe(false)
})

test('native form preserves local query, refuses external return targets and revokes the cookie', async ({ browser, baseURL }) => {
  const page = await browser.newPage({ baseURL, javaScriptEnabled: false, ignoreHTTPSErrors: baseURL.startsWith('https:') })
  try {
    await page.goto('/account/catalogue?offset=36&limit=12')
    await page.getByLabel('Username').fill('reader')
    await page.getByLabel('Password').fill(password)
    await page.getByRole('button', { name: 'Sign in' }).click()
    await expect(page).toHaveURL(baseURL + '/account/catalogue?offset=36&limit=12')
    expect((await page.goto('/admin')).status()).toBe(403)
    await page.goto('/profile')
    await page.getByText('Sign out').click()
    await expect(page).toHaveURL(baseURL + '/')
    expect((await page.request.get('/api/auth/me')).status()).toBe(401)
    await page.goto('/login?next=//elsewhere.invalid')
    await expect(page.locator('input[name=next]')).toHaveValue('/profile')
  } finally { await page.close() }
})

test('login and mutation CSRF, session rotation, other sessions, ownership and current grants', async ({ baseURL }) => {
  const clients = []
  async function fresh() {
    const client = await request.newContext({ baseURL, ignoreHTTPSErrors: baseURL.startsWith('https:') })
    clients.push(client)
    return client
  }
  try {
    const admin = await fresh()
    const visitor = await fresh()
    const other = await fresh()
    const data = { username: 'operator', password: 'wrong' }
    expect((await admin.post('/api/auth/login', { data })).status()).toBe(403)
    const { csrf } = await (await admin.get('/api/auth/csrf')).json()
    expect((await admin.post('/api/auth/login', { headers: csrfHeaders(baseURL, csrf), data })).status()).toBe(401)
    const first = await login(admin, baseURL, 'operator')
    const before = (await admin.storageState()).cookies.find(c => c.name.endsWith('strata_session'))
    const op = await login(admin, baseURL, 'operator')
    expect(op.sessionId).not.toBe(first.sessionId)
    expect((await visitor.get('/api/auth/me', { headers: { Cookie: before.name + '=' + before.value } })).status()).toBe(401)
    const guest = await login(visitor, baseURL, 'visitor')
    const second = await login(other, baseURL, 'visitor')
    expect((await visitor.get('/api/admin/users')).status()).toBe(403)
    const sessions = await (await visitor.get('/api/auth/sessions')).json()
    expect(sessions).toContain(guest.sessionId)
    expect(sessions).toContain(second.sessionId)
    const ownHeaders = csrfHeaders(baseURL, guest.csrf)
    const headers = csrfHeaders(baseURL, op.csrf)
    for (const bad of [{ Origin: baseURL }, csrfHeaders(baseURL, 'missing'), csrfHeaders('https://elsewhere.invalid', op.csrf)]) {
      expect((await admin.post('/api/auth/logout', { headers: bad })).status()).toBe(403)
    }
    const revoke = '/api/auth/sessions/' + second.sessionId
    expect((await admin.delete(revoke, { headers })).status()).toBe(404)
    expect((await visitor.delete(revoke, { headers: { Origin: baseURL } })).status()).toBe(403)
    expect((await visitor.delete(revoke, { headers: ownHeaders })).status()).toBe(204)
    expect((await other.get('/api/auth/me')).status()).toBe(401)
    const path = '/api/admin/users/' + guest.userId + '/roles'
    const grant = { roles: ['Manager', 'Customer'] }
    expect((await admin.put(path, { data: grant })).status()).toBe(403)
    expect((await admin.put(path, { data: grant, headers })).status()).toBe(204)
    expect((await visitor.get('/api/admin/users')).status()).toBe(200)
    expect((await visitor.get('/account')).status()).toBe(200)
    expect((await visitor.put(path, { data: grant, headers: ownHeaders })).status()).toBe(403)
    expect((await admin.put(path, { data: { roles: [] }, headers })).status()).toBe(204)
    expect((await visitor.get('/account')).status()).toBe(403)
    expect((await admin.post('/api/auth/logout', { headers })).status()).toBe(204)
  } finally { await Promise.all(clients.map(c => c.dispose())) }
})
