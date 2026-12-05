/**
 * The checked state of a checkbox bound to a boolean or to an array of
 * values (Vue's native checkbox v-model semantics).
 */
export function isChecked(model: unknown, value: unknown, fallback: unknown): boolean {
    if (Array.isArray(model)) {
        return model.some((entry) => entry == value)
    }
    if (model === undefined) {
        return !!fallback
    }

    return !!model
}

export function nextModel(model: unknown, value: unknown, checked: boolean): unknown {
    if (Array.isArray(model)) {
        return checked ? [...model, value] : model.filter((entry) => entry != value)
    }

    return checked
}

let counter = 0

export function randomId(prefix: string): string {
    counter += 1

    return `${prefix}-${Math.random().toString(36).slice(2, 8)}${counter}`
}
