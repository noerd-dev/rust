import { afterEach, describe, expect, it, vi } from 'vitest'

vi.mock('@inertiajs/vue3', () => ({ router: { on: vi.fn() } }))

import { screenRequest } from '../../resources/js/runtime/http'

function versionConflict(location: string, finalUrl: string): Response {
    const response = new Response('', { status: 409, headers: { 'X-Inertia-Location': location } })
    Object.defineProperty(response, 'url', { value: finalUrl })

    return response
}

describe('screenRequest', () => {
    afterEach(() => vi.unstubAllGlobals())

    // A new asset version: the server sends the frame back to its own URL, which is no page.
    it('reloads the page a frame belongs to on a new asset version', async () => {
        window.history.replaceState(null, '', '/customers?page=2')
        const frame = 'http://localhost/noerd/screen/customer::customers-list?id='
        vi.stubGlobal('fetch', vi.fn(async () => versionConflict(frame, frame)))

        expect(await screenRequest('/noerd/screen/customer::customers-list?id=', { frame: true })).toEqual({
            kind: 'location',
            url: 'http://localhost/customers?page=2',
        })
    })

    it('follows a location the server sends a frame elsewhere', async () => {
        vi.stubGlobal('fetch', vi.fn(async () => versionConflict('http://localhost/login', 'http://localhost/noerd/screen/zz')))

        expect(await screenRequest('/noerd/screen/zz', { frame: true })).toEqual({ kind: 'location', url: 'http://localhost/login' })
    })
})

describe('screenRequest order', () => {
    afterEach(() => vi.unstubAllGlobals())

    // An action and the render it redirects to must not interleave with another screen's request.
    it('sends screen requests one after another', async () => {
        const log: string[] = []
        const releases: Array<() => void> = []
        vi.stubGlobal('fetch', vi.fn((url: string) => {
            log.push(`start ${url}`)

            return new Promise<Response>((resolve) => releases.push(() => {
                log.push(`end ${url}`)
                resolve(new Response('', { status: 500 }))
            }))
        }))

        const first = screenRequest('/a', { method: 'POST' }).catch(() => null)
        const second = screenRequest('/b', { method: 'POST' }).catch(() => null)
        await vi.waitFor(() => expect(releases).toHaveLength(1))
        releases[0]()
        await vi.waitFor(() => expect(releases).toHaveLength(2))
        releases[1]()
        await Promise.all([first, second])

        expect(log).toEqual(['start /a', 'end /a', 'start /b', 'end /b'])
    })
})
