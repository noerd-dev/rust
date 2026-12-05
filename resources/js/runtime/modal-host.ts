import type { App } from 'vue'
import { router } from '@inertiajs/vue3'
import {
    closeAllModals,
    closeTopModal,
    installNoerdModal,
    openModal,
    resizeTopModal,
    restoreFlashedModal,
    type ModalRequest,
} from '@noerd/modal-vue'
import { bus, type EventParams } from './bus'
import { postJson } from './http'
import { __ } from './i18n'

let installed = false

/**
 * Connect the modal stack of noerd/modal with the screen runtime: the
 * `noerdModal`, `closeTopModal`, `closeAllModals` and `resizeTopModal` events of any screen
 * drive the stack, and the stack's events (`refreshList-…`,
 * `modal-closed-global`) reach the screens. Every visit (the initial page load
 * included) closes the stack of the previous page and opens the modal the new
 * page flashed (`noerd.modal` of the shared props, a routed-modal deep link).
 */
export function installModalHost(app: App): void {
    if (installed) {
        return
    }
    installed = true

    installNoerdModal(app, {
        router,
        sharedProp: 'noerd.modal',
        post: (url, body) => postJson(url, body),
        emit: (event, params = {}) => bus.dispatch(event, params),
        translate: (key) => __(key),
    })

    bus.on('noerdModal', (params) => {
        void openModal(normalizeRequest(params)).catch((error) => console.error('[noerd] modal could not open', error))
    })
    bus.on('closeTopModal', () => closeTopModal())
    bus.on('closeAllModals', () => closeAllModals())
    // A quick-create dialog became the full record (QuickCreateExitHook).
    bus.on('resizeTopModal', () => resizeTopModal())
}

/** The package's restore, kept under this module for the layout. */
export { restoreFlashedModal }

function normalizeRequest(params: EventParams): ModalRequest {
    if (Array.isArray(params)) {
        const [modalComponent, args, source, position, size] = params as any[]

        return { modalComponent, arguments: args, source, position, size }
    }

    return params as ModalRequest
}

export interface ModalOpenOptions {
    source?: string | null
    position?: 'center' | 'right' | null
    size?: 'default' | 'narrow' | null
}

export interface ModalRouteOptions extends ModalOpenOptions {
    fallbackComponent?: string | null
    rewriteUrl?: boolean
}

/**
 * Open a screen in a modal: modal('crm::task-create-modal', {...}).
 */
export function modal(component: string, args: Record<string, unknown> = {}, options: ModalOpenOptions = {}): void {
    bus.dispatch('noerdModal', { modalComponent: component, arguments: args, ...options })
}

/**
 * Open the screen behind a named Route::screen() route in a modal and show
 * the route URL: modalRoute('crm.account.detail', { modelId: 5 }).
 */
export function modalRoute(route: string, args: Record<string, unknown> = {}, options: ModalRouteOptions = {}): void {
    const request: ModalRequest & Record<string, unknown> = {
        route,
        arguments: args,
        source: options.source ?? null,
        position: options.position ?? null,
        size: options.size ?? null,
    }

    if (options.fallbackComponent) {
        request.modalComponent = options.fallbackComponent
    }
    if (options.rewriteUrl === false) {
        request.rewriteUrl = false
    }

    bus.dispatch('noerdModal', request)
}
