/**
 * The default event channel of the stack. The stack reports `refreshList-{source}`
 * when a modal opened by `source` closes and `modal-closed-global` once the
 * stack is empty. A host with its own event bus replaces the channel through
 * `configureModals({ emit })`; then these listeners hear nothing.
 */

export type ModalEventHandler = (params: Record<string, unknown>) => void

const listeners = new Map<string, Set<ModalEventHandler>>()

/**
 * Listen to a stack event; returns the function that stops listening.
 */
export function onModalEvent(event: string, handler: ModalEventHandler): () => void {
    if (!listeners.has(event)) {
        listeners.set(event, new Set())
    }
    listeners.get(event)!.add(handler)

    return () => {
        listeners.get(event)?.delete(handler)
    }
}

export function emitModalEvent(event: string, params: Record<string, unknown> = {}): void {
    for (const handler of [...(listeners.get(event) ?? [])]) {
        handler(params)
    }
}

export function resetModalEventsForTests(): void {
    listeners.clear()
}
