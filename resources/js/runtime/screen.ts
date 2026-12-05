import { reactive, ref, shallowRef, toRaw, type Ref, type ShallowRef } from 'vue'
import { router } from '@inertiajs/vue3'
import { bus, type DispatchedEvent, type EventParams, type ListeningScreen } from './bus'
import { screenRequest, ScreenHttpError, toQuery, type ScreenResponse } from './http'
import { clearScreenError, reportScreenError } from './errors'
import { syncUrl, type UrlBinding } from './url'
import { screenPath } from './paths'

/**
 * The serialized screen the server renders (ScreenManager::payload()): the
 * `screen` prop of a page, of a frame and of every nested screen.
 */
export interface ScreenPayload {
    id: string
    name: string
    view: string
    layout: string
    title: string | null
    /** The URL that renders the screen (a page route, or its frame URL). */
    path: string
    state: Record<string, any>
    props: Record<string, any> | null
    errors: Record<string, string[]>
    events: DispatchedEvent[]
    listeners: string[]
    url: Record<string, UrlBinding>
    /** The state the browser holds and posts back with an action. */
    writable?: string[]
    /** A nested screen's mount: its parent screen, place and arguments — the same for a re-render of the same child. */
    mount?: string
}

export interface ScreenOptions {
    /** Mirror the #[Url] properties into the address bar (a modal screen without a route URL). */
    syncUrl?: boolean
    /** The page itself (actions may navigate) or a frame inside it (modal, nested screen). */
    mode?: 'page' | 'frame'
}

/** The URL of a screen frame: `/{prefix}/screen/{name}?{arguments}`. */
export function frameUrl(name: string, params: Record<string, unknown> = {}): string {
    const query = toQuery(params)

    return `${screenPath(name)}${query === '' ? '' : `?${query}`}`
}

/** The action URL of a screen: `{path}/_action/{method}`, the query kept. */
export function actionUrl(path: string, method: string): string {
    const [pathname, query] = splitUrl(path)
    const base = pathname.replace(/\/+$/, '')

    return `${base}/_action/${encodeURIComponent(method)}${query === '' ? '' : `?${query}`}`
}

interface Call {
    method: string
    params: unknown[] | Record<string, unknown>
    resolve: (value: unknown) => void
    reject: (reason: unknown) => void
}

/**
 * The client half of a screen: its form state (the public properties), its
 * render props, its errors and the queue of actions.
 *
 * Writes are local: set() changes the form state, the next action posts it
 * (`{state, params}` to `{path}/_action/{method}`); set(path, value,
 * { live: true }) runs an empty action at once (the server's updated hooks).
 * The answer is the screen as the action left it — adopted here, or, when the
 * action moved the page to another URL, an Inertia visit of that page.
 */
export class ScreenInstance implements ListeningScreen {
    readonly id: string
    readonly name: string
    readonly state: Record<string, any>
    readonly props: ShallowRef<Record<string, any>>
    readonly errors: Ref<Record<string, string[]>>
    readonly view: Ref<string>
    readonly title: Ref<string | null>
    readonly layout: Ref<string>
    readonly loading = ref(false)
    /** Names of the calls in flight, for per-button spinners (Button `loadingTarget`). */
    readonly loadingTargets = reactive(new Set<string>())

    private path: string
    private writable: string[] | null
    /** The state of the last server answer: what the reader changed since is `touched`. */
    private answeredState: Record<string, any> = {}
    private listeners: Set<string>
    private urlBindings: Record<string, UrlBinding>
    private queue: Call[] = []
    private flushing = false
    private unregister: (() => void) | null = null
    private options: ScreenOptions
    private destroyed = false
    private cleanups: Array<() => void> = []

    constructor(payload: ScreenPayload, options: ScreenOptions = {}) {
        this.id = payload.id
        this.name = payload.name
        this.path = payload.path
        this.writable = payload.writable ?? null
        this.state = reactive(cloneState(payload.state))
        this.props = shallowRef(payload.props ?? {})
        this.errors = ref(payload.errors ?? {})
        this.view = ref(payload.view)
        this.title = ref(payload.title)
        this.layout = ref(payload.layout)
        this.listeners = new Set(payload.listeners)
        this.urlBindings = payload.url ?? {}
        this.options = { mode: 'frame', ...options }
        this.unregister = bus.register(this)

        queueMicrotask(() => this.afterResponse(payload))
    }

    /**
     * Write a state path (`detailData.name`, `search`). Local unless live.
     */
    set(path: string, value: unknown, options: { live?: boolean; debounce?: number } = {}): Promise<unknown> | void {
        setPath(this.state, path, value)

        if (options.live) {
            return this.commit()
        }
    }

    /**
     * Read a state path.
     */
    get<T = any>(path: string): T {
        return getPath(this.state, path) as T
    }

    /**
     * Send the form state without calling an action (the server's updated hooks run).
     */
    commit(): Promise<unknown> {
        return this.call('$refresh')
    }

    /**
     * Run an action of the screen (`store`, `sortBy('name')`).
     */
    call(method: string, ...params: unknown[]): Promise<unknown> {
        return new Promise((resolve, reject) => {
            this.queue.push({ method, params, resolve, reject })
            void this.flush()
        })
    }

    /**
     * Whether a call of $method is in flight (no argument: any call).
     */
    isLoading(method?: string): boolean {
        return method ? this.loadingTargets.has(method) : this.loading.value
    }

    error(path: string): string | undefined {
        return this.errors.value[path]?.[0]
    }

    /**
     * Fire an event from the browser: as if the screen had dispatched it.
     */
    dispatch(name: string, params: EventParams = {}): void {
        bus.emit({ name, params }, this.id)
    }

    listensTo(event: string): boolean {
        return this.listeners.has(event)
    }

    receive(event: string, params: EventParams): void {
        void this.call('__dispatch', event, params)
    }

    /** The URL that renders this screen. */
    url(): string {
        return this.path
    }

    /**
     * Load the screen again from its URL (a list refreshed after a modal closed).
     */
    async reload(): Promise<void> {
        await this.adoptResponse(await screenRequest(this.path, { frame: true }))
    }

    /**
     * Adopt a fresh payload of this screen.
     */
    replace(payload: ScreenPayload): void {
        this.path = payload.path
        this.writable = payload.writable ?? null
        replaceObject(this.state, cloneState(payload.state))
        this.answeredState = cloneState(payload.state)
        if (payload.props !== null) {
            this.props.value = payload.props
        }
        this.errors.value = payload.errors ?? {}
        this.view.value = payload.view
        this.title.value = payload.title
        this.listeners = new Set(payload.listeners)
        this.urlBindings = payload.url ?? {}
        this.afterResponse(payload)
    }

    /**
     * Run $cleanup when the screen is destroyed (a pending timer of its own).
     */
    onDestroy(cleanup: () => void): void {
        this.cleanups.push(cleanup)
    }

    destroy(): void {
        this.destroyed = true
        this.cleanups.splice(0).forEach((cleanup) => cleanup())
        this.unregister?.()
        this.unregister = null
    }

    private async flush(): Promise<void> {
        if (this.flushing || this.queue.length === 0) {
            return
        }

        this.flushing = true
        const call = this.queue.shift()!

        this.loading.value = true
        this.loadingTargets.add(call.method)

        try {
            const response = await screenRequest(actionUrl(this.path, call.method), {
                method: 'POST',
                body: { state: this.postedState(), touched: this.touchedRoots(), params: call.params },
                frame: this.options.mode === 'frame',
            })

            await this.adoptResponse(response)
            clearScreenError()
            call.resolve(response)
        } catch (error) {
            call.reject(error)
            handleScreenError(error)
        } finally {
            this.loadingTargets.delete(call.method)
            this.loading.value = this.loadingTargets.size > 0
            this.flushing = false

            if (this.queue.length > 0) {
                void this.flush()
            }
        }
    }

    /**
     * What the browser posts: its form state (no server-only configuration).
     */
    /**
     * The state roots the reader changed since the last answer. The server
     * restores the rest first and applies these last, so their updated hooks
     * win over the restored values (the stateless remount replays the state).
     */
    private touchedRoots(): string[] {
        return Object.keys(this.state).filter((key) => JSON.stringify(this.state[key]) !== JSON.stringify(this.answeredState[key]))
    }

    private postedState(): Record<string, unknown> {
        const state = cloneState(this.state)

        if (this.writable === null) {
            return state
        }

        return Object.fromEntries(Object.entries(state).filter(([key]) => this.writable!.includes(key)))
    }

    private async adoptResponse(response: ScreenResponse): Promise<void> {
        if (this.destroyed || response.kind === 'download') {
            return
        }

        if (response.kind === 'location') {
            window.location.href = response.url

            return
        }

        const payload = response.page.props?.screen as ScreenPayload | undefined

        // The screen as the action left it, at the URL it already shows: adopt
        // it here (an Inertia visit would close the modals of the page).
        if (payload && payload.name === this.name && (this.options.mode === 'frame' || sameUrl(response.url, window.location.href))) {
            this.replace(payload)

            return
        }

        if (this.options.mode === 'frame') {
            router.visit(relative(response.url))

            return
        }

        // The page moved (a new record's URL, another page): an Inertia visit
        // of the page object the server already answered with.
        router.push({
            url: relative(response.page.url ?? response.url),
            component: response.page.component,
            props: response.page.props,
            preserveScroll: true,
            preserveState: payload?.name === this.name,
        })
    }

    private afterResponse(payload: ScreenPayload): void {
        if (this.destroyed) {
            return
        }

        if (this.options.syncUrl) {
            syncUrl(this.urlBindings, this.state)
        }

        for (const event of payload.events ?? []) {
            bus.emit(event, this.id)
        }

        payload.events = []
    }
}

function handleScreenError(error: unknown): void {
    if (error instanceof ScreenHttpError && (error.status === 419 || error.status === 401)) {
        window.location.reload()

        return
    }

    console.error('[noerd] screen request failed', error)
    reportScreenError(error)
}

/**
 * Load a screen as a frame (a modal, a screen the client mounts by name):
 * `loadScreen(frameUrl('crm::task-detail', { modelId: 5 }))`.
 */
export async function loadScreen(url: string): Promise<ScreenPayload> {
    const response = await screenRequest(url, { frame: true })

    if (response.kind !== 'page' || !response.page.props?.screen) {
        throw new Error(`Loading [${url}] returned no screen.`)
    }

    return response.page.props.screen as ScreenPayload
}

function splitUrl(url: string): [string, string] {
    const index = url.indexOf('?')

    return index === -1 ? [url, ''] : [url.slice(0, index), url.slice(index + 1)]
}

function relative(url: string): string {
    const parsed = new URL(url, window.location.origin)

    return parsed.pathname + parsed.search + parsed.hash
}

function sameUrl(a: string, b: string): boolean {
    const left = new URL(a, window.location.origin)
    const right = new URL(b, window.location.origin)

    return left.pathname === right.pathname && left.search === right.search
}

/**
 * A deep copy of server state. A page payload arrives inside the reactive
 * Inertia page props — structuredClone() refuses Vue proxies, so the raw
 * object is cloned (JSON is all the server sends).
 */
export function cloneState(state: Record<string, any>): Record<string, any> {
    return JSON.parse(JSON.stringify(toRaw(state) ?? {}))
}

export function getPath(target: any, path: string): unknown {
    return path.split('.').reduce((value, key) => (value == null ? undefined : value[key]), target)
}

export function setPath(target: any, path: string, value: unknown): void {
    const keys = path.split('.')
    let current = target

    keys.slice(0, -1).forEach((key, index) => {
        if (current[key] === null || typeof current[key] !== 'object') {
            current[key] = {}
        } else if (Array.isArray(current[key]) && !isIndex(keys[index + 1])) {
            // PHP serialises an empty (or list) array as a JSON array: a named
            // key written into it would be lost by JSON.stringify.
            current[key] = { ...current[key] }
        }
        current = current[key]
    })

    current[keys[keys.length - 1]] = value
}

function isIndex(key: string | undefined): boolean {
    return key !== undefined && /^\d+$/.test(key)
}

function replaceObject(target: Record<string, any>, source: Record<string, any>): void {
    for (const key of Object.keys(target)) {
        if (!(key in source)) {
            delete target[key]
        }
    }

    Object.assign(target, source)
}
