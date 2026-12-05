import type { ScreenPayload } from '../../runtime/screen'

/**
 * The shape of `screen.props.list` — NoerdListPresentation::presentList().
 * Everything is resolved on the server; the views only draw it.
 */

export type ListTarget =
    | { kind: 'route'; route: string; component: string | null; arguments: Record<string, unknown> | unknown[] }
    | { kind: 'component'; component: string; arguments: Record<string, unknown> | unknown[] }
    | { kind: 'method'; method: string; params: unknown[] }

export interface ListShortcut {
    shortcut: string
    badge: string
}

export interface ListHeaderAction {
    index: number | null
    label: string
    heroicon: string | null
    target: ListTarget
    shortcut?: ListShortcut | null
}

export interface ListOption {
    value: string
    label: string
}

export interface ColumnFilterData {
    kind: 'bool' | 'options' | 'text'
    value: string
    active: boolean
    emptiness: boolean | null
    options: ListOption[]
    placeholder: string
}

export interface ListColumn {
    field: string
    label: string
    type: string
    align: string
    widthPercent: number
    minWidth: number | string | null
    sortable: boolean
    translatable: boolean
    filter: ColumnFilterData | null
}

export interface CellRendererData {
    key: string
    view: string | null
    value: unknown
    text: string
    row: Record<string, unknown>
    column: Record<string, unknown>
}

export interface ListPreviewData {
    url: string | null
    icon: string | null
    class: string
    label: string
}

export interface RowActionData {
    label: string
    heroicon: string | null
    target: ListTarget
    confirm: string | null
}

export interface ListCell {
    kind: string
    action?: string
    label?: string
    text?: string
    inputType?: string
    truthy?: boolean
    applicable?: boolean
    model?: string
    live?: boolean
    badgeWithText?: { badge: string; variant: string; text: string }
    coloredText?: { text: string; class: string; prefix: string; prefixClass: string; icon: string | null; iconClass: string; styled: boolean }
    click?: { method: string; param: unknown }
    target?: ListTarget | null
    preview?: ListPreviewData | null
    actions?: RowActionData[] | null
    renderer?: CellRendererData
}

export interface ListRow {
    key: string
    position: number
    id: string
    cells: ListCell[]
}

export interface GridCard {
    key: string
    position: number
    id: string
    preview: ListPreviewData | null
    cells: Array<{ text: string; isBadge: boolean; renderer?: CellRendererData }>
}

export interface ListPagination {
    pageName: string
    currentPage: number
    lastPage: number
    perPage: number
    total: number
    count: number
    from: number | null
    to: number | null
    onFirstPage: boolean
    hasMorePages: boolean
    summary: string
    links: Array<{ url: string | null; label: string; page: number | null; active: boolean }>
    perPageOptions: number[]
}

export interface HeaderFilterData {
    label: string
    column: string
    kind: 'picklist' | 'date'
    value: string
    options: ListOption[]
    valueLabel: string
    isCustomDate: boolean
}

export interface FilterChip {
    field: string
    label: string
    value: string
}

export interface ListHeaderData {
    total: number | null
    totalFormatted: string | null
    views: Array<{ key: string; title: string; appLabel: string; active: boolean }>
    search: ListShortcut | null
    csv: boolean
    secondary: ListHeaderAction[]
    primary: ListHeaderAction[]
    registry: ScreenPayload[]
    filters: HeaderFilterData[]
    chips: FilterChip[]
    hasClearAll: boolean
    hasFilters: boolean
    hasFilterRow: boolean
    /** Search, CSV export or `style: secondary` actions (NoerdList::hasCollapsibleControls()). */
    hasCollapsibleControls?: boolean
    /** Any generic control at all — what a custom header slot gets injected (NoerdList::hasHeaderControls()). */
    hasControls?: boolean
}

export interface BulkActionData {
    label: string
    variant: string
    heroicon: string | null
    method: string
    params: unknown[]
    confirm: string | null
}

export interface GridControlsData {
    class: string
    filters: Array<{ field: string; label: string; filter: ColumnFilterData }>
    sortColumns: Array<{ field: string; label: string }>
}

export interface MinimalListData {
    columns: Array<{ label: string; align: string }>
    rows: Array<{ position: number; cells: Array<{ text: string; isBadge: boolean; preview?: ListPreviewData | null; renderer?: CellRendererData }> }>
    showMore: { route: string | null; component: string | null; arguments: Record<string, unknown> | unknown[] } | null
}

export interface ListData {
    listId: string
    disableModal: boolean
    objectAccessDenied: boolean
    compact: boolean
    /** A tab bar above the list supplies the gap under the page header (not compact/minimal). */
    tabsTopPadding?: boolean
    mode: 'table' | 'grid' | 'minimal'
    title?: string
    description?: string | null
    sortField?: string
    sortAsc?: boolean
    columns?: ListColumn[]
    rows?: ListRow[] | GridCard[]
    rowCount?: number
    emptyAction?: ListHeaderAction | null
    multiSelect?: boolean
    returnsSelection?: boolean
    showLineNumbers?: boolean
    bulkActions?: BulkActionData[]
    pagination?: ListPagination | null
    /** The summary row under the table, one entry per column (null text = empty cell). */
    summary?: Array<{ text: string | null; alignRight: boolean }> | null
    header?: ListHeaderData | null
    grid?: GridControlsData | null
    minimal?: MinimalListData
}
