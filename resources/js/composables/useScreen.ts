import { inject, provide, type InjectionKey } from 'vue'
import type { ScreenInstance } from '../runtime/screen'

export const SCREEN_KEY: InjectionKey<ScreenInstance> = Symbol('noerd.screen')

/**
 * The screen the current view belongs to.
 */
export function useScreen(): ScreenInstance {
    const screen = inject(SCREEN_KEY, null)

    if (!screen) {
        throw new Error('useScreen() is only available inside a screen view.')
    }

    return screen
}

export function useOptionalScreen(): ScreenInstance | null {
    return inject(SCREEN_KEY, null)
}

export function provideScreen(screen: ScreenInstance): void {
    provide(SCREEN_KEY, screen)
}
