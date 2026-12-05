import type { App, Component } from 'vue'
import {
    configureModals,
    keepFlashedModal,
    resetAfterNavigation,
    restoreSharedModalState,
    seedFullscreen,
    useModalPanel,
    type ModalOptions,
    type SharedModalState,
} from './store'

export * from './store'
export * from './context'
export * from './events'
export { defaultPost, ModalHttpError } from './http'
export { createModalContent } from './content'
export { createFocusTrap, type FocusTrap } from './focus-trap'
export { default as ModalStack } from './components/ModalStack.vue'
export { default as ModalPanel } from './components/ModalPanel.vue'

/**
 * The part of Inertia's router the stack needs (`import { router } from '@inertiajs/vue3'`).
 * Passed in by the host, so the package imports no Inertia adapter itself.
 */
export interface ModalRouter {
    on(
        event: 'navigate',
        callback: (event: { detail: { page: { props: Record<string, unknown> }; type?: 'initial' | 'visit' | 'history' | string } }) => void,
    ): unknown
}

export interface InstallModalOptions extends Partial<ModalOptions> {
    /**
     * Inertia's router: every visit closes the stack of the previous page and
     * opens the modal the new page flashed (a deep link), seeding the
     * fullscreen preference from the shared props. A visit that comes back to
     * the routed modal already open (a reload, a `back()` redirect) keeps the
     * stack; a page restored from the browser history reopens nothing.
     */
    router?: ModalRouter
    /**
     * Dot path of the shared prop holding `ModalState::toArray()`; default
     * `noerdModal`. null: the host restores the shared state itself.
     */
    sharedProp?: string | null
    /** A customised panel published by `php artisan noerd-modal:publish-panel`. */
    panel?: Component | null
}

let routerInstalled = false

/**
 * Install the stack: configure the transport, the event channel and the
 * translation function and — given the router, followed once however often
 * this runs — close the stack and restore the shared state on every visit.
 * The stack itself is rendered by the host layout: `<ModalStack :content="…" />`.
 */
export function installNoerdModal(_app?: App, installOptions: InstallModalOptions = {}): void {
    const { router, sharedProp = 'noerdModal', panel, ...modalOptions } = installOptions

    configureModals(modalOptions)

    if (panel !== undefined) {
        useModalPanel(panel)
    }

    if (!router || routerInstalled) {
        return
    }
    routerInstalled = true

    router.on('navigate', (event) => {
        const state = sharedProp ? ((readPath(event.detail.page.props, sharedProp) as SharedModalState | null | undefined) ?? null) : null
        const fromHistory = event.detail.type === 'history'

        if (!fromHistory && keepFlashedModal(state?.open, !!state?.fullscreen)) {
            return
        }

        resetAfterNavigation()

        if (!sharedProp) {
            return
        }

        if (fromHistory) {
            // The page comes from the browser history: its flashed modal was
            // opened (and closed) when the page was first shown.
            seedFullscreen(!!state?.fullscreen)

            return
        }

        restoreSharedModalState(state)
    })
}

export function resetInstallForTests(): void {
    routerInstalled = false
}

function readPath(source: Record<string, unknown>, path: string): unknown {
    return path.split('.').reduce<unknown>((value, key) => (value && typeof value === 'object' ? (value as Record<string, unknown>)[key] : undefined), source)
}
