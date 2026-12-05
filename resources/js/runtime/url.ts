/**
 * Mirrors the #[Url] properties of a screen into the address bar with
 * history.replaceState — never a new history entry.
 */

export interface UrlBinding {
    as: string
    keep: boolean
    except: unknown
}

export function syncUrl(bindings: Record<string, UrlBinding>, state: Record<string, any>): void {
    const entries = Object.entries(bindings)
    if (entries.length === 0) {
        return
    }

    const url = new URL(window.location.href)
    let changed = false

    for (const [property, binding] of entries) {
        const value = state[property]
        const before = url.search

        removeParam(url.searchParams, binding.as)

        if (!isEmpty(value) && !isExcepted(value, binding.except)) {
            appendParam(url.searchParams, binding.as, value)
        } else if (binding.keep) {
            url.searchParams.set(binding.as, '')
        }

        changed ||= url.search !== before
    }

    if (changed) {
        replaceUrl(url.toString())
    }
}

/**
 * Replace the address bar URL, keeping the Inertia history state. With an
 * encrypted history `state.page` is ciphertext (an ArrayBuffer): it is kept
 * as it is — spreading it would destroy the entry.
 */
export function replaceUrl(url: string): void {
    const state = window.history.state
    if (state && typeof state === 'object' && 'page' in state && state.page && typeof state.page === 'object' && typeof state.page.url === 'string') {
        window.history.replaceState({ ...state, page: { ...state.page, url: relative(url) } }, '', url)

        return
    }

    window.history.replaceState(state, '', url)
}

export function removeQueryParam(name: string): void {
    const url = new URL(window.location.href)
    const before = url.search
    removeParam(url.searchParams, name)
    if (url.search !== before) {
        replaceUrl(url.toString())
    }
}

function relative(url: string): string {
    const parsed = new URL(url, window.location.origin)

    return parsed.pathname + parsed.search + parsed.hash
}

function isEmpty(value: unknown): boolean {
    if (value === null || value === undefined || value === '') {
        return true
    }
    if (Array.isArray(value)) {
        return value.length === 0
    }
    if (typeof value === 'object') {
        return Object.values(value as object).every((item) => isEmpty(item))
    }

    return false
}

function isExcepted(value: unknown, except: unknown): boolean {
    return except !== null && except !== undefined && String(value) === String(except)
}

function removeParam(params: URLSearchParams, name: string): void {
    for (const key of Array.from(params.keys())) {
        if (key === name || key.startsWith(`${name}[`)) {
            params.delete(key)
        }
    }
}

function appendParam(params: URLSearchParams, name: string, value: unknown): void {
    if (value !== null && typeof value === 'object') {
        for (const [key, item] of Object.entries(value as Record<string, unknown>)) {
            if (!isEmpty(item)) {
                appendParam(params, `${name}[${key}]`, item)
            }
        }

        return
    }

    params.set(name, typeof value === 'boolean' ? (value ? '1' : '0') : String(value))
}
