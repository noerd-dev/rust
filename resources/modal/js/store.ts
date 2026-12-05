import { markRaw, reactive, ref, shallowRef, type Component } from 'vue'
import { emitModalEvent } from './events'
import { defaultPost } from './http'

/**
 * The modal stack of noerd/modal: every open modal, top last. A modal shows a
 * component of the host (the host's content renderer mounts it), may carry a
 * route URL shown while it is open, and refreshes its opener on close.
 */

export interface ModalRequest {
    modalComponent?: string | null
    arguments?: Record<string, unknown> | string | number | null
    route?: string | null
    rewriteUrl?: boolean
    position?: 'center' | 'right' | null
    size?: 'default' | 'narrow' | null
    source?: string | null
}

export interface ResolvedModal {
    component: string
    arguments: Record<string, unknown>
    position: 'center' | 'right'
    size: 'default' | 'narrow'
    url: string | null
    /** The named route the URL belongs to (only while `url` is set). */
    route?: string | null
    urlParameters: string[]
    forceFullscreen: boolean
    source: string | null
    /** Identifies one flashed deep link (`ModalState`), so a page reported twice opens it once. */
    id?: string | null
}

export interface ModalEntry extends ResolvedModal {
    key: string
    iteration: number
    /** Drives the enter/leave transition. */
    open: boolean
    closing: boolean
}

export interface ModalOptions {
    /** POST endpoint that resolves a request (ModalController::open). */
    openEndpoint: string
    fullscreenEndpoint: string
    /** Fires a stack event back to the host (`refreshList-…`, `modal-closed-global`). */
    emit: (event: string, params?: Record<string, unknown>) => void
    translate: (key: string) => string
    post: (url: string, body: unknown) => Promise<any>
}

const LOADING_TIMEOUT = 10000
const CLOSE_DELAY = 200

export const modals = reactive<ModalEntry[]>([])
export const modalFullscreen = ref(false)
export const modalLoading = ref(false)

let options: ModalOptions = {
    openEndpoint: '/noerd-modal/open',
    fullscreenEndpoint: '/noerd-modal/fullscreen',
    emit: (event, params = {}) => emitModalEvent(event, params),
    translate: (key) => key,
    post: (url, body) => defaultPost(url, body),
}

let loadingTimeout: ReturnType<typeof setTimeout> | null = null
let preModalScrollbarWidth = 0
let iteration = 0
const urlStack: string[] = []

export function configureModals(overrides: Partial<ModalOptions>): void {
    options = { ...options, ...overrides }
}

export function modalOptions(): ModalOptions {
    return options
}

export function showModalLoading(): void {
    modalLoading.value = true
    if (loadingTimeout) {
        clearTimeout(loadingTimeout)
    }
    loadingTimeout = setTimeout(() => (modalLoading.value = false), LOADING_TIMEOUT)
}

export function hideModalLoading(): void {
    modalLoading.value = false
    if (loadingTimeout) {
        clearTimeout(loadingTimeout)
        loadingTimeout = null
    }
}

export function measurePreModalScrollbarWidth(): void {
    if (modals.length > 0) {
        return
    }
    preModalScrollbarWidth = Math.max(0, window.innerWidth - document.documentElement.clientWidth)
}

/**
 * Open a modal: resolve it on the server (route → component, URL, size) and
 * push it onto the stack.
 */
export async function openModal(request: ModalRequest): Promise<ModalEntry | null> {
    measurePreModalScrollbarWidth()
    showModalLoading()

    try {
        const response = await options.post(options.openEndpoint, request)
        const resolved: ResolvedModal | null = response?.modal ?? null

        if (!resolved) {
            hideModalLoading()

            return null
        }

        return pushModal(resolved)
    } catch (error) {
        hideModalLoading()
        throw error
    }
}

/**
 * Push an already resolved modal (the deep link of a routed modal).
 */
export function pushModal(resolved: ResolvedModal): ModalEntry {
    iteration++

    const entry: ModalEntry = {
        ...resolved,
        key: `modal-${Date.now().toString(36)}-${iteration}`,
        iteration: modals.length + 1,
        open: false,
        closing: false,
    }

    if (modals.length === 0) {
        lockScroll()
    }

    modals.push(entry)

    if (resolved.url) {
        const previous = new URL(window.location.href)
        resolved.urlParameters.forEach((param) => previous.searchParams.delete(param))
        urlStack.push(previous.toString())
        // After the mounted screen synced its own URL parameters.
        setTimeout(() => replaceUrl(resolved.url!), 0)
    }

    setTimeout(() => {
        const live = modals.find((modal) => modal.key === entry.key)
        if (live) {
            live.open = true
        }
    }, 0)

    return entry
}

/**
 * The record a routed modal shows got a new identity (a record created in the
 * modal): resolve the same route with the new arguments and show its URL, so
 * a reload or a copied link opens the record instead of an empty form.
 */
export async function retargetModal(key: string, args: Record<string, unknown>): Promise<void> {
    const entry = modals.find((modal) => modal.key === key)

    if (!entry || !entry.url || !entry.route) {
        return
    }

    const response = await options.post(options.openEndpoint, { route: entry.route, modalComponent: entry.component, arguments: args })
    const url: string | null = response?.modal?.url ?? null

    if (!url || url === entry.url) {
        return
    }

    const previousUrl = entry.url
    entry.arguments = args
    entry.url = url

    if (sameLocation(window.location.href, previousUrl)) {
        replaceUrl(url)
    }
}

function sameLocation(current: string, url: string): boolean {
    const a = new URL(current, window.location.origin)
    const b = new URL(url, window.location.origin)
    a.searchParams.sort()
    b.searchParams.sort()

    return a.pathname === b.pathname && a.search === b.search
}

/**
 * The modal's content rendered (or failed to): end the loading overlay; a
 * failed mount removes the modal without a trace.
 */
export function modalReady(key: string, failed = false): void {
    hideModalLoading()

    if (failed) {
        const index = modals.findIndex((modal) => modal.key === key)
        if (index !== -1) {
            finishClose(modals[index], false)
        }
    }
}

/**
 * Close the top modal with its leave transition. A second close during the
 * transition does not close the modal below as well.
 */
export function closeTopModal(): void {
    const top = topModal()

    if (!top || top.closing) {
        return
    }

    top.closing = true
    top.open = false
    setTimeout(() => finishClose(top, true), CLOSE_DELAY)
}

/**
 * Change the width of the top modal (a narrow quick-create dialog that became
 * the full record after its first save).
 */
export function resizeTopModal(size: 'default' | 'narrow' = 'default'): void {
    const top = topModal()

    if (top && !top.closing) {
        top.size = size
    }
}

export function closeAllModals(): void {
    if (modals.length === 0) {
        return
    }

    for (const modal of [...modals].reverse()) {
        clearUrlParameters(modal)
        if (modal.url) {
            restoreUrl()
        }
        refreshSource(modal)
    }

    modals.splice(0)
    resetModalState(true)
    options.emit('modal-closed-global')
}

export interface ModalOpenOptions {
    /** The opener: it receives `refreshList-{source}` when the modal closes. */
    source?: string | null
    position?: 'center' | 'right' | null
    size?: 'default' | 'narrow' | null
}

export interface ModalRouteOptions extends ModalOpenOptions {
    /** The component to open when the route is not registered (or names no modal component). */
    fallbackComponent?: string | null
    /** false keeps the browser URL while the modal is open. */
    rewriteUrl?: boolean
}

/**
 * Open a component in a modal: modal('AccountDetail', { modelId: 5 }).
 */
export function modal(component: string, args: Record<string, unknown> = {}, opts: ModalOpenOptions = {}): Promise<ModalEntry | null> {
    return openModal({ modalComponent: component, arguments: args, ...opts })
}

/**
 * Open the component behind a named modal route (`Route::modal()`) and show
 * the route URL while it is open: modalRoute('accounts.show', { modelId: 5 }).
 */
export function modalRoute(route: string, args: Record<string, unknown> = {}, opts: ModalRouteOptions = {}): Promise<ModalEntry | null> {
    const request: ModalRequest = {
        route,
        arguments: args,
        source: opts.source ?? null,
        position: opts.position ?? null,
        size: opts.size ?? null,
    }

    if (opts.fallbackComponent) {
        request.modalComponent = opts.fallbackComponent
    }
    if (opts.rewriteUrl === false) {
        request.rewriteUrl = false
    }

    return openModal(request)
}

/**
 * The modal state the server shares with every page (`ModalState::toArray()`):
 * the modal a deep link flashed and the session's fullscreen preference.
 */
export interface SharedModalState {
    open?: ResolvedModal | null
    fullscreen?: boolean
}

/**
 * Seed the fullscreen preference and open the modal a deep link flashed —
 * once, however often a page reports it: layout mount and `navigate`, and
 * again when the browser restores the page from its history (back/forward).
 */
export function restoreFlashedModal(flashed: ResolvedModal | null | undefined, fullscreen: boolean): void {
    seedFullscreen(fullscreen)

    if (!flashed || !flashed.component || alreadyRestored(flashed)) {
        return
    }

    rememberRestored(flashed)

    if (!isFlashedModalOpen(flashed)) {
        pushModal(flashed)
    }
}

/**
 * Whether the stack already shows the modal a page flashed (same component,
 * same URL).
 */
export function isFlashedModalOpen(flashed: ResolvedModal | null | undefined): boolean {
    if (!flashed || !flashed.component) {
        return false
    }

    return modals.some((modal) => modal.component === flashed.component && sameModalUrl(modal.url, flashed.url))
}

/**
 * A visit made while a routed modal was open came back to that modal: an
 * Inertia reload or a `back()` redirect targets the address bar, which is the
 * modal's URL, and the modal route answers with its base page and the modal
 * flashed. The stack is already showing it — keep it (and what the user typed)
 * and put the modal's URL back, which the visit replaced with the base page's.
 */
export function keepFlashedModal(flashed: ResolvedModal | null | undefined, fullscreen: boolean): boolean {
    if (!flashed?.url || !isFlashedModalOpen(flashed)) {
        return false
    }

    initialFullscreen = fullscreen
    rememberRestored(flashed)

    const routed = [...modals].reverse().find((modal) => modal.url)
    if (routed?.url && !sameLocation(window.location.href, routed.url)) {
        replaceUrl(routed.url)
    }

    return true
}

function sameModalUrl(a: string | null | undefined, b: string | null | undefined): boolean {
    if (!a || !b) {
        return (a ?? null) === (b ?? null)
    }

    return sameLocation(a, b)
}

const RESTORED_KEY = 'noerd-modal.restored'
const RESTORED_LIMIT = 50
let restored: string[] | null = null

/** The flashed deep links this tab already opened (kept across reloads). */
function restoredIds(): string[] {
    if (restored === null) {
        try {
            const stored = JSON.parse(window.sessionStorage.getItem(RESTORED_KEY) ?? '[]')
            restored = Array.isArray(stored) ? stored.filter((id): id is string => typeof id === 'string') : []
        } catch {
            restored = []
        }
    }

    return restored
}

function alreadyRestored(flashed: ResolvedModal): boolean {
    return !!flashed.id && restoredIds().includes(flashed.id)
}

function rememberRestored(flashed: ResolvedModal): void {
    if (!flashed.id || alreadyRestored(flashed)) {
        return
    }

    restored = [...restoredIds(), flashed.id].slice(-RESTORED_LIMIT)

    try {
        window.sessionStorage.setItem(RESTORED_KEY, JSON.stringify(restored))
    } catch {
        // Storage is unavailable (private mode, quota): the ids live for this page only.
    }
}

export function restoreSharedModalState(state: SharedModalState | null | undefined): void {
    restoreFlashedModal(state?.open ?? null, !!state?.fullscreen)
}

export function topModal(): ModalEntry | undefined {
    return modals[modals.length - 1]
}

export function isTopModal(entry: ModalEntry): boolean {
    return topModal()?.key === entry.key
}

/**
 * How far below the top the modal sits (0 = top): drives the depth scaling.
 */
export function modalDepth(entry: ModalEntry): number {
    const index = modals.findIndex((modal) => modal.key === entry.key)

    return index === -1 ? 0 : modals.length - 1 - index
}

export function toggleFullscreen(): void {
    modalFullscreen.value = !modalFullscreen.value
    initialFullscreen = modalFullscreen.value
    void options.post(options.fullscreenEndpoint, { fullscreen: modalFullscreen.value }).catch(() => undefined)
}

/**
 * Inertia navigated away: the new page has no modal, nothing is owed back.
 */
export function resetAfterNavigation(): void {
    if (modals.length === 0) {
        return
    }

    modals.splice(0)
    resetModalState(false)
}

function finishClose(entry: ModalEntry, refresh: boolean): void {
    const index = modals.findIndex((modal) => modal.key === entry.key)
    if (index === -1) {
        return
    }

    clearUrlParameters(entry)
    if (entry.url) {
        restoreUrl()
    }

    modals.splice(index, 1)

    if (refresh) {
        refreshSource(entry)
    }

    if (modals.length === 0) {
        resetModalState(true)
        options.emit('modal-closed-global')
    }
}

function refreshSource(entry: ModalEntry): void {
    if (entry.source) {
        const source = entry.source.includes('.') ? entry.source.slice(entry.source.lastIndexOf('.') + 1) : entry.source
        options.emit(`refreshList-${source}`)
    }
}

function clearUrlParameters(entry: ModalEntry): void {
    if (entry.urlParameters.length === 0) {
        return
    }

    const url = new URL(window.location.href)
    let changed = false

    for (const param of entry.urlParameters) {
        for (const key of Array.from(url.searchParams.keys())) {
            if (key === param || key.startsWith(`${param}[`)) {
                url.searchParams.delete(key)
                changed = true
            }
        }
    }

    if (changed) {
        replaceUrl(url.toString())
    }
}

function restoreUrl(): void {
    const previous = urlStack.pop()
    if (previous) {
        replaceUrl(previous)
    }
}

function replaceUrl(url: string): void {
    const state = window.history.state
    // Inertia keeps its page in the history state: keep its URL in step with
    // the address bar. An encrypted page (`encryptHistory`) is left untouched.
    if (state && typeof state === 'object' && state.page && typeof state.page === 'object' && typeof state.page.url === 'string') {
        const parsed = new URL(url, window.location.origin)
        window.history.replaceState({ ...state, page: { ...state.page, url: parsed.pathname + parsed.search + parsed.hash } }, '', url)

        return
    }
    window.history.replaceState(state, '', url)
}

function lockScroll(): void {
    const scrollY = window.scrollY
    document.body.dataset.scrollY = String(scrollY)

    if (preModalScrollbarWidth > 0) {
        document.documentElement.style.overflowY = 'scroll'
    }

    document.body.style.position = 'fixed'
    document.body.style.top = `-${scrollY}px`
    document.body.style.width = '100%'
}

function resetModalState(restoreScroll: boolean): void {
    modalFullscreen.value = initialFullscreen
    const scrollY = document.body.dataset.scrollY || '0'
    document.body.style.position = ''
    document.body.style.top = ''
    document.body.style.width = ''
    document.body.style.paddingRight = ''
    document.body.style.overflowY = ''
    document.documentElement.style.overflowY = ''
    document.documentElement.style.paddingRight = ''
    if (restoreScroll) {
        window.scrollTo(0, parseInt(scrollY, 10))
    }
    hideModalLoading()
    if (modals.length === 0) {
        urlStack.length = 0
    }
}

let initialFullscreen = false

/**
 * The session's fullscreen preference (shared Inertia prop).
 */
export function seedFullscreen(value: boolean): void {
    initialFullscreen = value
    modalFullscreen.value = value
}

export function syncFullscreenPreference(value: boolean): void {
    initialFullscreen = value
}

export function resetForTests(): void {
    modals.splice(0)
    urlStack.length = 0
    modalFullscreen.value = false
    modalLoading.value = false
    iteration = 0
    restored = []
    try {
        window.sessionStorage.removeItem(RESTORED_KEY)
    } catch {
        // No storage: nothing to clear.
    }
}

export function urlStackForTests(): string[] {
    return urlStack
}

/**
 * A published, customised panel (`php artisan noerd-modal:publish-panel`)
 * replaces the package's ModalPanel for every modal: `useModalPanel(Panel)`.
 * It keeps the panel's contract — the `modal` prop, the default slot and the
 * MODAL_CONTEXT it provides.
 */
export const modalPanel = shallowRef<Component | null>(null)

export function useModalPanel(panel: Component | null): void {
    modalPanel.value = panel ? markRaw(panel) : null
}
