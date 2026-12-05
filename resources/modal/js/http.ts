/**
 * The default transport of the stack: a same-origin JSON POST carrying the
 * session's XSRF token (Laravel's `XSRF-TOKEN` cookie), so the package works
 * in any Inertia host without axios. A host with its own client replaces it
 * through `configureModals({ post })`.
 */

export class ModalHttpError extends Error {
    constructor(
        public status: number,
        public body: unknown,
    ) {
        super(`Modal request failed with status ${status}`)
    }
}

function xsrfToken(): string | null {
    const match = document.cookie.match(/(?:^|;\s*)XSRF-TOKEN=([^;]+)/)

    return match ? decodeURIComponent(match[1]) : null
}

export async function defaultPost(url: string, body: unknown): Promise<any> {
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
        body: JSON.stringify(body ?? {}),
    })

    const isJson = (response.headers.get('content-type') ?? '').includes('json')

    if (!response.ok) {
        throw new ModalHttpError(response.status, isJson ? await response.json().catch(() => null) : await response.text())
    }

    return isJson ? response.json() : null
}
