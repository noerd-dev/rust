/**
 * The event bus of the screen runtime: events a screen fires on the server (`$this->dispatch()`) and
 * events the views fire in the browser reach every mounted screen that
 * listens to them (its server listener runs) and every JS handler.
 */

export type EventParams = Record<string, unknown> | unknown[]

export interface DispatchedEvent {
    name: string
    params: EventParams
    self?: boolean
    to?: string
}

export interface ListeningScreen {
    id: string
    name: string
    listensTo(event: string): boolean
    receive(event: string, params: EventParams): void
}

type Handler = (params: EventParams, event: DispatchedEvent & { sourceId?: string }) => void

const handlers = new Map<string, Set<Handler>>()
const screens = new Set<ListeningScreen>()

export const bus = {
    /**
     * Listen to an event in JS. Returns the function that stops listening.
     */
    on(name: string, handler: Handler): () => void {
        if (!handlers.has(name)) {
            handlers.set(name, new Set())
        }
        handlers.get(name)!.add(handler)

        return () => handlers.get(name)?.delete(handler)
    },

    /**
     * Fire an event: to the JS handlers, then to the listening screens.
     * `self` narrows it to the source screen, `to` to screens of one name.
     */
    emit(event: DispatchedEvent, sourceId?: string): void {
        const params = event.params ?? []

        handlers.get(event.name)?.forEach((handler) => handler(params, { ...event, sourceId }))

        for (const screen of Array.from(screens)) {
            if (event.self && screen.id !== sourceId) {
                continue
            }
            if (event.to && screen.name !== event.to) {
                continue
            }
            if (screen.listensTo(event.name)) {
                screen.receive(event.name, params)
            }
        }

        window.dispatchEvent(new CustomEvent(`noerd:${event.name}`, { detail: params }))
    },

    /**
     * Shorthand for a browser-side dispatch with named parameters.
     */
    dispatch(name: string, params: EventParams = {}): void {
        bus.emit({ name, params })
    },

    register(screen: ListeningScreen): () => void {
        screens.add(screen)

        return () => screens.delete(screen)
    },

    screens(): ListeningScreen[] {
        return Array.from(screens)
    },
}

/**
 * The value of a dispatched parameter: named (`modelId: 5`) or positional.
 */
export function param<T = unknown>(params: EventParams, name: string, index = 0): T | undefined {
    if (Array.isArray(params)) {
        return params[index] as T | undefined
    }

    if (name in params) {
        return params[name] as T
    }

    const values = Object.values(params)

    return values[index] as T | undefined
}
