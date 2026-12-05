import { computed, type WritableComputedRef } from 'vue'

/**
 * A checkbox bound to a screen value that may arrive as 1/0 or "1"/"0" from
 * the database: checked is the value's truthiness, a
 * toggle writes a boolean.
 */
export function checkboxModel(model: WritableComputedRef<any>): WritableComputedRef<boolean> {
    return computed({
        get: () => {
            const value = model.value

            return value === true || value === 1 || value === '1' || value === 'true'
        },
        set: (checked: boolean) => {
            model.value = checked
        },
    })
}
