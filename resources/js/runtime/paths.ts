import { usePage } from '@inertiajs/vue3'

let screenBase = '/noerd/screen'

/**
 * Seed the screen base outside an Inertia page (tests).
 */
export function setScreenBase(base: string): void {
    screenBase = base.replace(/\/+$/, '')
}

/**
 * A path below the screen endpoints (`/{prefix}/screen`). The server shares the
 * base, because the noerd URL prefix is a setting of the installation.
 */
export function screenPath(path = ''): string {
    try {
        const shared = (usePage()?.props as any)?.noerd?.paths?.screen

        if (typeof shared === 'string' && shared !== '') {
            screenBase = shared.replace(/\/+$/, '')
        }
    } catch {
        // outside a component setup: the last known base
    }

    const rest = path.replace(/^\/+/, '')

    return rest === '' ? screenBase : `${screenBase}/${rest}`
}

/** The endpoint the files of a screen form are uploaded to. */
export function uploadEndpoint(): string {
    return screenPath('upload')
}
