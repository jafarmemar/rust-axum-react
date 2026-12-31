import { test as base, expect } from '@playwright/test'

// Run the pre-existing workspace and navigation contracts with an actual login.
export const test = base.extend({
  context: async ({ context, baseURL }, use) => {
    const challenge = await context.request.get('/api/auth/csrf')
    const { csrf } = await challenge.json()
    const result = await context.request.post('/api/auth/login', {
      headers: { Origin: baseURL, 'X-CSRF-Token': csrf },
      data: { username: 'operator', password: process.env.PLAYWRIGHT_SAMPLE_PASSWORD },
    })
    expect(result.status()).toBe(200)
    await use(context)
  },
})
export { expect }
