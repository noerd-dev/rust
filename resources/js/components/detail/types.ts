import type { ScreenPayload } from '../../runtime/screen'
import type { PositionContext } from './positions/types'

/**
 * The view data of a page/detail as Noerd\Support\DetailPresenter builds it
 * (`screen.props.value` of every NoerdPage/NoerdDetail screen).
 */

/** One `showIf` / `showIfNot` condition: `value` null = the property is truthy. */
export interface Condition {
    path: string
    value: string | null
    negate: boolean
}

/** The server data an element template read while rendering (DetailPresenter::enrich()). */
export interface ResolvedFieldData {
    options?: SelectOption[]
    display?: { format: string; text: string; phone: string }
    spacerClass?: string
    method?: string
    /** The `step` of a number input, null on every other type. */
    step?: string | null
    previewUrl?: string | null
    mediaAvailable?: boolean
    controlClasses?: string
    [key: string]: unknown
}

export interface SelectOption {
    value: string | number
    label: string
}

/** The YAML field array (theme, number and readonly already applied by the block). */
export interface FieldConfig {
    name?: string
    label?: string
    type?: string
    theme?: string
    number?: number
    readonly?: boolean
    required?: boolean
    placeholder?: string | null
    live?: boolean
    step?: string | number | null
    options?: Array<SelectOption | string>
    helpText?: string | null
    resolved?: ResolvedFieldData
    [key: string]: any
}

export type Span = 'full' | number

export interface FieldEntry {
    kind: 'field'
    key: string
    type: string
    name: string | null
    theme: string
    /** Grid columns of the entry: 'full' or 1–12. */
    span: Span
    highlighted: boolean
    show: Condition[] | null
    hasPreviousValue: boolean
    previousValue: string | null
    context: { helpText: string | null; translatable: boolean; highlighted: boolean }
    /** `include`: a field component; `screen`: a nested screen (relation fields). */
    renderer: 'include' | 'screen'
    /** The server render target (`themes::compact.input`, `noerd::noerd-relation-field`). */
    target: string | null
    /** The element basename (`input-select`). */
    element: string | null
    /** Row chrome around an element the theme does not ship. */
    chrome: 'none' | 'numbered' | 'compact'
    field: FieldConfig
    extra: Record<string, any>
    child: ScreenPayload | null
}

export interface NestedBlockEntry {
    kind: 'block'
    key: string
    span: Span
    show: Condition[] | null
    block: BlockData
}

export type BlockEntry = FieldEntry | NestedBlockEntry

export interface BlockData {
    title: string | null
    description: string | null
    theme: string
    gridClasses: string
    cols: string
    headerActions: ScreenPayload[]
    fields: BlockEntry[]
}

export interface TabEntry {
    kind: 'panel' | 'modal' | 'route'
    label: string
    show: Condition[] | null
    number?: number
    modalRoute?: string | null
    modalComponent?: string | null
    arguments?: Record<string, unknown> | unknown[]
    href?: string | null
    active?: boolean
}

export interface PanelData {
    number: number
    show: Condition[] | null
    block: BlockData
}

export interface CurrencyConfig {
    code: string
    symbol: string
    decimal_separator: string
    thousands_separator: string
    symbol_position: 'before' | 'after'
}

export interface FormData {
    quickCreate: boolean
    tabs: TabEntry[]
    panels: PanelData[]
    quickBlock: BlockData | null
    currency: CurrencyConfig
    language: string | null
}

export interface DetailAction {
    label: string
    heroicon: string | null
    show: Condition[] | null
    url: string | null
    newTab: boolean
    modal: { route: string | null; component: string | null; arguments: Record<string, unknown> | unknown[] } | null
    method: string | null
    params: unknown[]
    confirm: string | null
    loading: string | null
    /** The theme's button size (theme.yml `buttonClasses`), null for the default. */
    buttonClasses: string | null
}

export interface PageChrome {
    id: string
    embedded: boolean
    disableModal: boolean
    objectReadBlocked: boolean
    quickCreate: boolean
    modelId: string | number | null
    canSave: boolean
    canDelete: boolean
    canWrite: boolean
    canCreate: boolean
    shortcuts: { save?: string; delete?: string }
    deleteMessage: string
    theme: string
    buttonClasses: string | null
    modalTitle: string
    /** Vertical body padding (false for a list host, which brings its own spacing). */
    bodyPadding?: boolean
    /** The screen has tabs (`currentTab`): its body becomes a flex column. */
    hasCurrentTab?: boolean
    showDelete: boolean
    showSave: boolean
    deleteLabel: string | null
    actions: DetailAction[]
    /** The page's position-block context (theme, currency, locale). */
    positions?: PositionContext
}

export interface EmbeddedScreen {
    key: string
    title?: string | null
    description?: string | null
    component: string
    params: Record<string, unknown>
}

export interface PageProps {
    page: PageChrome
    isDetail?: boolean
    form: FormData | null
    lists: EmbeddedScreen[]
    widgets: EmbeddedScreen[]
    relationBox: { key: string; component?: string; params: Record<string, unknown> } | null
    embeddedDetail: ScreenPayload | null
    relationTitles?: Record<string, string>
}

/** Arguments the server sent as `[]` when empty (a PHP empty array). */
export function objectArgs(args: Record<string, unknown> | unknown[] | null | undefined): Record<string, unknown> {
    return args && !Array.isArray(args) ? args : {}
}

// Written out so Tailwind sees every class.
const spanClasses: Record<number, string> = {
    1: 'sm:col-span-1',
    2: 'sm:col-span-2',
    3: 'sm:col-span-3',
    4: 'sm:col-span-4',
    5: 'sm:col-span-5',
    6: 'sm:col-span-6',
    7: 'sm:col-span-7',
    8: 'sm:col-span-8',
    9: 'sm:col-span-9',
    10: 'sm:col-span-10',
    11: 'sm:col-span-11',
    12: 'sm:col-span-12',
}

/** The grid classes of a block entry. */
export function spanClass(span: Span): string {
    return span === 'full' ? 'col-span-full' : `col-span-1 ${spanClasses[span] ?? 'sm:col-span-12'}`
}

/** A highlighted field tints its controls. */
export const HIGHLIGHT_CLASSES = '[&_input:not([type=checkbox])]:bg-amber-50 [&_select]:bg-amber-50 [&_textarea]:bg-amber-50 [&_[contenteditable]]:bg-amber-50'

/** The look of a detail action button in the theme's size. */
export function actionClasses(buttonClasses: string | null): string {
    let size = buttonClasses ?? 'px-2.5 py-1.5 text-xs'
    if (!size.includes('rounded')) {
        size += ' rounded-md'
    }

    return `inline-flex cursor-pointer items-center gap-1.5 border border-gray-300 bg-white font-medium text-gray-700 shadow-xs hover:bg-gray-100 ${size}`
}
