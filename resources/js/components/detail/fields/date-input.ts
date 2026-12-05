import type { ScreenInstance } from '../../../runtime/screen'

/**
 * noerdDateInput: a date/time input only holds the part the control can
 * show — a datetime string from the model is trimmed to its date (10) or
 * time (5) prefix, deferred like `$wire.set(name, value, false)`.
 */
export function trimDateValue(screen: ScreenInstance, name: string, type: string): void {
    const length = type === 'date' ? 10 : type === 'time' ? 5 : null
    if (length === null || !name) {
        return
    }

    const value = screen.get(name)
    if (typeof value === 'string' && value.length > length) {
        screen.set(name, value.substring(0, length))
    }
}
