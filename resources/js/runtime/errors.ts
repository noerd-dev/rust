import { ref } from 'vue'
import { ScreenHttpError } from './http'
import { __ } from './i18n'

/**
 * The message of the last screen request the server refused or failed —
 * shown by the layout (ScreenErrorNotice), so a click that did nothing never
 * stays unexplained.
 */
export const screenError = ref<string | null>(null)

export function reportScreenError(error: unknown): void {
    const status = error instanceof ScreenHttpError ? error.status : 0

    if (status === 403) {
        screenError.value = __('You are not allowed to do this.')
    } else if (status === 404) {
        screenError.value = __('This record no longer exists.')
    } else if (status === 429) {
        screenError.value = __('Too many requests. Please wait a moment.')
    } else if (status === 0) {
        screenError.value = __('The server could not be reached. Please check your connection.')
    } else {
        screenError.value = __('Something went wrong. Please try again.')
    }
}

export function clearScreenError(): void {
    screenError.value = null
}
