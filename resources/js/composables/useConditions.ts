import { getPath, type ScreenInstance } from '../runtime/screen'
import type { Condition } from '../components/detail/types'

/**
 * The `showIf` / `showIfNot` conditions of a field, tab or action against the
 * screen state (the structured conditions of DetailPresenter::conditions()):
 * a bare path is JavaScript-truthy, `{field, value}` compares
 * `String(value ?? '') === value`. All conditions combine with AND.
 */
export function conditionsHold(conditions: Condition[] | null | undefined, state: Record<string, any>): boolean {
    if (!conditions || conditions.length === 0) {
        return true
    }

    return conditions.every((condition) => {
        const actual = getPath(state, condition.path)
        const holds = condition.value === null ? !!actual : String(actual ?? '') === condition.value

        return condition.negate ? !holds : holds
    })
}

export function useConditions(screen: ScreenInstance) {
    return (conditions: Condition[] | null | undefined): boolean => conditionsHold(conditions, screen.state)
}
