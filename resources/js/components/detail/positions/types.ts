import { inject, provide, type InjectionKey, type Ref } from 'vue'
import { unwrap } from '../../ui/context'

/**
 * The resolved theme values of a position table — what
 * NoerdPositionRow::presentNoerdPositionRow() sends as `positionTheme`.
 * The defaults are those of Noerd\Support\ThemeDefinition.
 */
export interface PositionTheme {
    name: string
    numbersRows: boolean
    controlClasses: string
    controlSize: string
    buttonClasses: string | null
    cellClasses: string
    rowClasses: string
    tableClasses: string
    headCellClasses: string
    sectionPadding: string
    totalsPadding: string
    /** The control height class (`h-10`), for text and checkbox cells. */
    textHeight: string
}

export const DEFAULT_POSITION_THEME: PositionTheme = {
    name: 'default',
    numbersRows: false,
    controlClasses:
        'w-full border rounded-lg block appearance-none text-base sm:text-sm py-2 h-10 leading-[1.375rem] ps-3 pe-3 bg-white text-zinc-700 placeholder-zinc-400 shadow-xs border-zinc-200 border-b-zinc-300/80 focus:outline-none focus:ring-2 focus:ring-brand-border focus:ring-offset-2 disabled:text-zinc-500 disabled:bg-zinc-50 disabled:shadow-none',
    controlSize: 'md',
    buttonClasses: null,
    cellClasses: 'pr-3 pt-2 align-middle',
    rowClasses: 'w-full',
    tableClasses: 'table table-sm w-full',
    headCellClasses: 'pr-3 pb-1',
    sectionPadding: 'py-8',
    totalsPadding: 'pt-6',
    textHeight: 'h-10',
}

/**
 * What the host page presents for its position blocks (DetailPresenter::chrome()
 * `positions`, Noerd\Support\Positions\PositionTheme::context()): the theme of
 * the page resolved on the server, and the tenant currency and format locale the
 * totals use. DetailPage provides it, so a module's position block needs no props.
 */
export interface PositionContext {
    theme: PositionTheme
    currency: string
    locale: string
}

export const POSITION_CONTEXT_KEY: InjectionKey<Ref<PositionContext | null> | PositionContext | null> = Symbol.for('noerd.positions.context')

export function providePositionContext(context: Ref<PositionContext | null> | PositionContext | null): void {
    provide(POSITION_CONTEXT_KEY, context)
}

/** The host's position context as a getter (it follows the page props). Call within setup. */
export function usePositionContext(): () => PositionContext | null {
    const context = inject(POSITION_CONTEXT_KEY, null)

    return () => unwrap(context) ?? null
}

/**
 * A partial theme completed with the theme of the host page, then the defaults.
 * Call within setup (it injects the host's position context).
 */
export function usePositionTheme(theme: () => Partial<PositionTheme> | null | undefined): () => PositionTheme {
    const context = inject(POSITION_CONTEXT_KEY, null)

    return () => positionTheme(theme() ?? unwrap(context)?.theme ?? null)
}

/** A partial theme (or none) completed with the defaults. */
export function positionTheme(theme: Partial<PositionTheme> | null | undefined): PositionTheme {
    return { ...DEFAULT_POSITION_THEME, ...(theme ?? {}) }
}

/** One cell of a position row, as presentNoerdPositionRow() sends it (`positionCells`). */
export interface PositionCell {
    field: string
    type: 'text' | 'number' | 'date' | 'checkbox' | 'select' | string
    width: string
    editable: boolean
    change: string | null
    step: number | string | null
    placeholder: string
    options: { value: unknown; label: string }[]
    isArray: boolean
    display: string | null
}

/** A resolved position column (header data of the table). */
export interface PositionColumnData {
    field: string
    label?: string
    width?: string
}
