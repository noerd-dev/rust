import { router } from '@inertiajs/vue3'

/**
 * The transport of the screen runtime. A screen is an Inertia page, so its
 * requests speak the Inertia protocol (`X-Inertia`, the asset version, an
 * Inertia page object as the answer):
 *
 * - a frame (a modal or a nested screen) loads with `GET /{prefix}/screen/{name}`;
 * - an action is `POST {screen url}/_action/{method}`, answered by a 303 back
 *   to the screen, which fetch follows with a GET — the answer is the page
 *   object of the screen as the action left it.
 *
 * `X-Noerd-Frame` marks a request that is no page load of its own.
 */

export class ScreenHttpError extends Error {
    constructor(
        public status: number,
        public body: unknown,
    ) {
        super(`Screen request failed with status ${status}`)
    }
}

/** The Inertia page object of a response. */
export interface InertiaPage {
    component: string
    props: Record<string, any>
    url: string
    version: string | null
    flash?: Record<string, unknown>
    [key: string]: unknown
}

export type ScreenResponse =
    /** An Inertia page object; url: where the request ended (after the redirect). */
    | { kind: 'page'; page: InertiaPage; url: string }
    /** A file the action answered with (a CSV export): handed to the browser. */
    | { kind: 'download' }
    /** The server asked for a full visit (a new asset version, an external redirect). */
    | { kind: 'location'; url: string }

let version: string | null = null
let following = false

/**
 * Follow the asset version of every visit (called once when the app boots;
 * screen requests send it like Inertia's own requests do).
 */
export function followInertiaVersion(): void {
    if (following) {
        return
    }
    following = true
    router.on('navigate', (event) => {
        version = (event.detail.page.version as string | null) ?? null
    })
}

/** The asset version of the current page: the initial page, then every visit's. */
function currentVersion(): string | null {
    followInertiaVersion()

    if (version === null) {
        version = initialPage()?.version ?? null
    }

    return version
}

/** The page object Inertia rendered into the document (script tag or `data-page`). */
function initialPage(): InertiaPage | null {
    const source = document.querySelector('script[data-page="app"]')?.textContent ?? (document.getElementById('app')?.dataset.page || null)

    try {
        return source ? (JSON.parse(source) as InertiaPage) : null
    } catch {
        return null
    }
}

function xsrfToken(): string | null {
    const match = document.cookie.match(/(?:^|;\s*)XSRF-TOKEN=([^;]+)/)

    return match ? decodeURIComponent(match[1]) : null
}

export interface ScreenRequestOptions {
    method?: 'GET' | 'POST'
    body?: unknown
    /** A frame: only the screen prop is needed, not the shared props of a page. */
    frame?: boolean
}

let pending: Promise<unknown> = Promise.resolve()

/**
 * One Inertia request of a screen. Screen requests run one after another: an
 * action answers with a redirect whose render picks up the outcome the action
 * left in the session (state, events, errors). A request running in between
 * (the second address field of a detail answering the same picker event) would
 * age that flash away or write an older session back over it.
 */
export function screenRequest(url: string, options: ScreenRequestOptions = {}): Promise<ScreenResponse> {
    const request = pending.then(() => sendScreenRequest(url, options))
    pending = request.catch(() => undefined)

    return request
}

async function sendScreenRequest(url: string, options: ScreenRequestOptions): Promise<ScreenResponse> {
    const headers: Record<string, string> = {
        Accept: 'text/html, application/xhtml+xml',
        'X-Requested-With': 'XMLHttpRequest',
        'X-Inertia': 'true',
    }

    const assetVersion = currentVersion()
    if (assetVersion !== null) {
        headers['X-Inertia-Version'] = assetVersion
    }
    if (options.frame) {
        headers['X-Noerd-Frame'] = '1'
        headers['X-Inertia-Partial-Component'] = 'noerd/Screen'
        headers['X-Inertia-Partial-Data'] = 'screen'
    }
    if (options.body !== undefined) {
        headers['Content-Type'] = 'application/json'
    }

    const token = xsrfToken()
    if (token) {
        headers['X-XSRF-TOKEN'] = token
    }

    const response = await fetch(url, {
        method: options.method ?? 'GET',
        credentials: 'same-origin',
        headers,
        body: options.body === undefined ? undefined : JSON.stringify(options.body),
    })

    const location = response.headers.get('x-inertia-location')
    if (response.status === 409 && location) {
        // A frame is no page of its own: a new asset version (the server
        // answers with the frame's own URL) reloads the page the frame is part of.
        return { kind: 'location', url: options.frame && samePath(location, response.url || url) ? window.location.href : location }
    }

    const contentType = response.headers.get('content-type') ?? ''

    if (!response.ok) {
        const errorBody = contentType.includes('json') ? await response.json().catch(() => null) : await response.text()
        throw new ScreenHttpError(response.status, errorBody)
    }

    if (response.headers.get('x-inertia') === 'true') {
        return { kind: 'page', page: (await response.json()) as InertiaPage, url: response.url }
    }

    if (contentType.includes('text/html')) {
        // A response outside Inertia (a plain redirect target): visit it.
        return { kind: 'location', url: response.url }
    }

    await downloadResponse(response)

    return { kind: 'download' }
}

function samePath(a: string, b: string): boolean {
    const base = window.location.origin

    return new URL(a, base).pathname === new URL(b, base).pathname
}

/**
 * POST JSON and parse the JSON answer (the endpoints that are no screens: the
 * modal stack's resolver).
 */
export async function postJson<T>(url: string, body: unknown): Promise<T> {
    const headers: Record<string, string> = {
        'Content-Type': 'application/json',
        Accept: 'application/json',
        'X-Requested-With': 'XMLHttpRequest',
    }

    const token = xsrfToken()
    if (token) {
        headers['X-XSRF-TOKEN'] = token
    }

    const response = await fetch(url, {
        method: 'POST',
        credentials: 'same-origin',
        headers,
        body: JSON.stringify(body),
    })

    const contentType = response.headers.get('content-type') ?? ''

    if (!response.ok) {
        const errorBody = contentType.includes('json') ? await response.json().catch(() => null) : await response.text()
        throw new ScreenHttpError(response.status, errorBody)
    }

    return (contentType.includes('json') ? await response.json() : null) as T
}

/**
 * The query string of a frame's arguments (`modelId=5&relations[accountId]=9`),
 * in PHP's bracket notation.
 */
export function toQuery(params: Record<string, unknown>): string {
    const search = new URLSearchParams()

    const append = (key: string, value: unknown): void => {
        if (value === undefined) {
            return
        }
        if (value !== null && typeof value === 'object') {
            for (const [child, item] of Object.entries(value as Record<string, unknown>)) {
                append(`${key}[${child}]`, item)
            }

            return
        }

        search.append(key, value === null ? '' : typeof value === 'boolean' ? (value ? '1' : '0') : String(value))
    }

    for (const [key, value] of Object.entries(params)) {
        append(key, value)
    }

    return search.toString()
}

async function downloadResponse(response: Response): Promise<void> {
    const blob = await response.blob()
    const disposition = response.headers.get('content-disposition') ?? ''
    const match = disposition.match(/filename\*?=(?:UTF-8'')?"?([^";]+)"?/i)
    const filename = match ? decodeURIComponent(match[1]) : 'download'
    const href = URL.createObjectURL(blob)
    const link = document.createElement('a')
    link.href = href
    link.download = filename
    document.body.appendChild(link)
    link.click()
    link.remove()
    setTimeout(() => URL.revokeObjectURL(href), 1000)
}
