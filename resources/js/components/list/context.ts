import { computed, inject, provide, type ComputedRef, type InjectionKey } from 'vue'
import { useModal } from '../../composables/useModal'
import type { ScreenInstance } from '../../runtime/screen'
import { cells } from '../../runtime/registry'
import type { CellRendererData, ListData, ListTarget } from './types'

/**
 * What every part of a list (header, table, grid, footer) shares: the screen,
 * its presented list data and the click handling of the server-resolved
 * targets.
 */
export interface ListContext {
    screen: ScreenInstance
    list: ComputedRef<ListData>
    /** Run a YAML target: open its modal or call the screen method. */
    run: (target: ListTarget | null | undefined, extraArguments?: Record<string, unknown>) => void
    /** A row click (`openListRow` or the column's `action:`) with the row id. */
    callRow: (method: string | undefined, id: string) => void
    /** Whether the record id is ticked (multi-select). */
    isSelected: (id: string) => boolean
}

const LIST_CONTEXT: InjectionKey<ListContext> = Symbol('noerd.list')

/**
 * The id as the server stores it in $selectedRecordIds: numeric ids are ints,
 * composite ids strings (NoerdList::normalizeRecordId()).
 */
export function normalizeRecordId(id: unknown): number | string {
    const text = String(id ?? '')

    return text !== '' && !Number.isNaN(Number(text)) ? Math.trunc(Number(text)) : text
}

/**
 * Arguments of a target: PHP serializes an empty object as [].
 */
function argumentsOf(value: Record<string, unknown> | unknown[] | null | undefined): Record<string, unknown> {
    return value && !Array.isArray(value) ? { ...value } : {}
}

export function createListContext(screen: ScreenInstance): ListContext {
    const { modal, modalRoute } = useModal()
    const list = computed(() => (screen.props.value.list ?? { mode: 'table', listId: '', disableModal: false, objectAccessDenied: false, compact: false }) as ListData)

    const run = (target: ListTarget | null | undefined, extraArguments: Record<string, unknown> = {}): void => {
        if (!target) {
            return
        }

        switch (target.kind) {
            case 'route':
                modalRoute(target.route, { ...argumentsOf(target.arguments), ...extraArguments }, { fallbackComponent: target.component })
                break
            case 'component':
                modal(target.component, { ...argumentsOf(target.arguments), ...extraArguments })
                break
            case 'method':
                void screen.call(target.method, ...(target.params ?? []))
                break
        }
    }

    const callRow = (method: string | undefined, id: string): void => {
        void screen.call(method || 'openListRow', id)
    }

    const isSelected = (id: string): boolean => {
        const selected = (screen.state.selectedRecordIds ?? []) as Array<number | string>
        const normalized = normalizeRecordId(id)

        return selected.some((value) => normalizeRecordId(value) === normalized)
    }

    const context: ListContext = { screen, list, run, callRow, isSelected }
    provide(LIST_CONTEXT, context)

    return context
}

/**
 * The surrounding list's context, or null outside a list (e.g. a custom
 * header slot of a list host, which renders next to the list, not in it).
 */
export function useOptionalListContext(): ListContext | null {
    return inject(LIST_CONTEXT, null)
}

export function useListContext(): ListContext {
    const context = inject(LIST_CONTEXT, null)

    if (!context) {
        throw new Error('useListContext() is only available inside a noerd list.')
    }

    return context
}

/**
 * The Vue renderer of a custom cell (`cell:` key of a column): registered in
 * the cells registry under the YAML key, under the server view name
 * (`accounting::cells.signed-amount`) or its file-convention form
 * (`accounting::signed-amount`). Null falls back to the column type.
 */
export function cellRenderer(renderer: CellRendererData | undefined) {
    if (!renderer) {
        return null
    }

    return (
        cells.get(renderer.key) ??
        cells.get(renderer.view) ??
        (renderer.view ? cells.get(renderer.view.replace('::cells.', '::')) : undefined) ??
        null
    )
}
