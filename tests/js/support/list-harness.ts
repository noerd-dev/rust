import { defineComponent, h, type Component } from 'vue'
import { mount, type VueWrapper } from '@vue/test-utils'
import { vi } from 'vitest'
import { ScreenInstance, type ScreenPayload } from '../../../resources/js/runtime/screen'
import { provideScreen } from '../../../resources/js/composables/useScreen'
import NoerdList from '../../../resources/js/components/list/NoerdList.vue'
import type { ListColumn, ListData, ListHeaderData, ListPagination, ListRow } from '../../../resources/js/components/list/types'

/**
 * Mount the list views against presented data shaped like
 * NoerdListPresentation::presentList() — the server half is covered by the
 * Pest suite, these tests cover what the Vue views draw from it.
 */

export type MountedList = { wrapper: VueWrapper; screen: ScreenInstance; calls: Array<[string, ...unknown[]]> }

export function column(field: string, overrides: Partial<ListColumn> = {}): ListColumn {
    return {
        field,
        label: field.charAt(0).toUpperCase() + field.slice(1),
        type: 'text',
        align: 'left',
        widthPercent: 50,
        minWidth: null,
        sortable: true,
        translatable: false,
        filter: null,
        ...overrides,
    }
}

export function textRow(id: string, position: number, texts: string[]): ListRow {
    return { key: id, position, id, cells: texts.map((text) => ({ kind: 'text', action: 'openListRow', inputType: 'text', text })) }
}

export function header(overrides: Partial<ListHeaderData> = {}): ListHeaderData {
    return {
        total: null,
        totalFormatted: null,
        views: [],
        search: { shortcut: 's', badge: 'S' },
        csv: false,
        secondary: [],
        primary: [],
        registry: [],
        filters: [],
        chips: [],
        hasClearAll: false,
        hasFilters: false,
        hasFilterRow: true,
        ...overrides,
    }
}

export function pagination(overrides: Partial<ListPagination> = {}): ListPagination {
    return {
        pageName: 'page',
        currentPage: 1,
        lastPage: 3,
        perPage: 1,
        total: 3,
        count: 1,
        from: 1,
        to: 1,
        onFirstPage: true,
        hasMorePages: true,
        summary: '1-1 of 3',
        links: [],
        perPageOptions: [10, 25, 50, 100, 200],
        ...overrides,
    }
}

export function tableList(overrides: Partial<ListData> = {}): ListData {
    return {
        listId: 'zz-list',
        disableModal: false,
        objectAccessDenied: false,
        compact: false,
        mode: 'table',
        title: 'Things',
        description: null,
        sortField: 'id',
        sortAsc: false,
        columns: [column('name')],
        rows: [textRow('1', 0, ['Alice'])],
        rowCount: 1,
        emptyAction: null,
        multiSelect: false,
        returnsSelection: false,
        showLineNumbers: false,
        bulkActions: [],
        pagination: null,
        header: header(),
        grid: null,
        ...overrides,
    }
}

export function screenFor(props: Record<string, unknown>, state: Record<string, unknown> = {}): { screen: ScreenInstance; calls: Array<[string, ...unknown[]]> } {
    const payload: ScreenPayload = {
        id: 'zz-screen',
        name: 'zz::list',
        view: 'noerd::list',
        layout: 'none',
        title: null,
        state: { search: '', perPage: 50, selectedRecordIds: [], ...state },
        path: '/zz-list',
        props,
        errors: {},
        events: [],
        listeners: [],
        url: {},
    }
    const screen = new ScreenInstance(payload)
    const calls: Array<[string, ...unknown[]]> = []
    // No server behind the test: record the calls instead of sending them.
    screen.call = vi.fn((method: string, ...params: unknown[]) => {
        calls.push([method, ...params])

        return Promise.resolve(null)
    })
    screen.set = vi.fn((path: string, value: unknown) => {
        screen.state[path] = value
    }) as ScreenInstance['set']

    return { screen, calls }
}

/**
 * Mount a list view (NoerdList by default) inside a screen whose props carry `list`.
 */
export function mountList(
    list: ListData,
    options: { state?: Record<string, unknown>; component?: Component; props?: Record<string, unknown>; slots?: Record<string, () => unknown> } = {},
): MountedList {
    const { screen, calls } = screenFor({ list }, options.state ?? {})
    const view = options.component ?? NoerdList

    const Host = defineComponent({
        setup() {
            provideScreen(screen)

            return () => h(view, options.props ?? {}, options.slots ?? {})
        },
    })

    const wrapper = mount(Host, { attachTo: document.body })

    return { wrapper, screen, calls }
}

/** Every element of the wrapper whose class list carries all given classes. */
export function withClasses(wrapper: VueWrapper, classes: string[]): Element[] {
    return Array.from(wrapper.element.querySelectorAll('*')).filter((element) => classes.every((name) => element.classList.contains(name)))
}
