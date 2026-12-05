import { computed, type WritableComputedRef } from 'vue'
import { useScreen } from './useScreen'
import type { ScreenInstance } from '../runtime/screen'

export interface ModelOptions {
    /** Live — send at once (or after `debounce` ms). */
    live?: boolean
    debounce?: number
    /** Blur — send when the input loses focus: call commit() yourself. */
    screen?: ScreenInstance
}

const timers = new WeakMap<ScreenInstance, Map<string, ReturnType<typeof setTimeout>>>()

/**
 * A screen path (`detailData.name`) as a v-model: reads the screen state, writes
 * deferred (sent with the next action) unless live.
 */
export function useModel<T = any>(path: string, options: ModelOptions = {}): WritableComputedRef<T> {
    const screen = options.screen ?? useScreen()

    return computed<T>({
        get: () => screen.get<T>(path),
        set: (value) => writeModel(screen, path, value, options),
    })
}

export function writeModel(screen: ScreenInstance, path: string, value: unknown, options: ModelOptions = {}): void {
    if (!options.live) {
        screen.set(path, value)

        return
    }

    if (!options.debounce) {
        void screen.set(path, value, { live: true })

        return
    }

    screen.set(path, value)
    let map = timers.get(screen)
    if (!map) {
        map = new Map()
        timers.set(screen, map)
        screen.onDestroy(() => cancelPendingWrites(screen))
    }
    clearTimeout(map.get(path))
    map.set(
        path,
        setTimeout(() => {
            map.delete(path)
            void screen.commit()
        }, options.debounce),
    )
}

/**
 * Drop the pending debounced writes of a screen (called when it is destroyed):
 * a timer firing later would post an action for a screen that is gone.
 */
export function cancelPendingWrites(screen: ScreenInstance): void {
    for (const timer of timers.get(screen)?.values() ?? []) {
        clearTimeout(timer)
    }
    timers.delete(screen)
}
