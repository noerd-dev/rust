import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, h } from 'vue'
import { cells } from '../../resources/js/runtime/registry'
import type { CellRendererData, ListCell, ListColumn, ListData } from '../../resources/js/components/list/types'
import { column, mountList, tableList, withClasses } from './support/list-harness'

/*
 | The markup half of the cell tests: TableCellTest.php, ListCellParityTest.php,
 | ShowLineNumbersTest.php, ListCellRendererTest.php and
 | MinimalShowMoreRouteTest.php — what the Vue list views draw from the cells
 | NoerdListPresentation presents.
 */

const modalHost = vi.hoisted(() => ({ modal: vi.fn(), modalRoute: vi.fn() }))
vi.mock('../../resources/js/runtime/modal-host', () => modalHost)

afterEach(() => {
    document.body.innerHTML = ''
    modalHost.modal.mockReset()
    modalHost.modalRoute.mockReset()
})

/** A one-row table whose only row (id 7) carries the given cells. */
function cellTable(cellsOfRow: ListCell[], columns: ListColumn[] = cellsOfRow.map((_, index) => column(`c${index}`)), overrides: Partial<ListData> = {}) {
    return mountList(tableList({ columns, rows: [{ key: '7', position: 0, id: '7', cells: cellsOfRow }], ...overrides }))
}

function minimalList(rows: NonNullable<ListData['minimal']>['rows'], showMore: NonNullable<ListData['minimal']>['showMore'] = null): ListData {
    return tableList({ mode: 'minimal', header: null, minimal: { columns: rows[0]?.cells.map((_, index) => ({ label: `C${index}`, align: 'left' })) ?? [], rows, showMore } })
}

describe('value cells', () => {
    it('renders a relation badge as a pill with the related record title', () => {
        const { wrapper } = cellTable([{ kind: 'relationBadge', action: 'openListRow', text: 'Erika Musterfrau' }])
        const pills = withClasses(wrapper, ['rounded-full'])

        expect(pills).toHaveLength(1)
        expect(pills[0].textContent?.trim()).toBe('Erika Musterfrau')
    })

    it('renders an empty cell for an empty foreign key', () => {
        const { wrapper } = cellTable([{ kind: 'relationBadge', action: 'openListRow', text: '' }])

        expect(wrapper.find('tbody td').exists()).toBe(true)
        expect(withClasses(wrapper, ['rounded-full'])).toHaveLength(0)
    })

    it('renders a plain text cell as a read-only input', () => {
        const { wrapper } = cellTable([{ kind: 'text', action: 'openListRow', inputType: 'text', text: 'Plain Value' }])
        const input = wrapper.find('tbody input')

        expect(input.exists()).toBe(true)
        expect((input.element as HTMLInputElement).value).toBe('Plain Value')
    })

    it('keeps a coloredText value on one line and exposes the full text as tooltip', () => {
        const coloredText = { text: 'A very long linked record title', class: 'bg-blue-100', prefix: '', prefixClass: '', icon: null, iconClass: '', styled: true }
        const { wrapper } = cellTable([{ kind: 'coloredText', action: 'openListRow', coloredText }])
        const chip = wrapper.find('span[title="A very long linked record title"]')

        expect(chip.exists()).toBe(true)
        expect(chip.classes()).toContain('truncate')
    })

    it('calls the presented click method of a coloredText cell with its argument as data', async () => {
        const coloredText = { text: 'Linked', class: 'bg-blue-100', prefix: '', prefixClass: '', icon: null, iconClass: '', styled: true }
        const { wrapper, calls } = cellTable([{ kind: 'coloredText', action: 'openListRow', coloredText, click: { method: 'openLinkedalert1', param: '1);alert(2' } }])

        await wrapper.find('span[title="Linked"]').trigger('click')

        expect(calls).toEqual([['openLinkedalert1', '1);alert(2']])
    })

    it('keeps a relationLink value on one line and exposes the full text as tooltip', () => {
        const { wrapper } = cellTable([{ kind: 'relationLink', action: 'openListRow', text: 'Vehicle A', target: { kind: 'component', component: 'zz::vehicle-detail', arguments: { modelId: 42 } } }])
        const link = wrapper.find('button[title="Vehicle A"]')

        expect(link.exists()).toBe(true)
        expect(link.find('span.truncate').text()).toBe('Vehicle A')
    })

    it('opens a relationLink route target through $modalRoute with the id argument', async () => {
        const { wrapper } = cellTable([
            { kind: 'relationLink', action: 'openListRow', text: 'Vehicle A', target: { kind: 'route', route: 'zz.cell.vehicle', component: null, arguments: { modelId: 42 } } },
        ])

        await wrapper.find('button[title="Vehicle A"]').trigger('click')

        expect(modalHost.modalRoute).toHaveBeenCalledWith('zz.cell.vehicle', { modelId: 42 }, expect.anything())
        expect(modalHost.modal).not.toHaveBeenCalled()
    })

    it('opens a relationLink component target through $modal with the id argument', async () => {
        const { wrapper } = cellTable([
            { kind: 'relationLink', action: 'openListRow', text: 'Vehicle A', target: { kind: 'component', component: 'zz::vehicle-detail', arguments: { vehicleId: 42 } } },
        ])

        await wrapper.find('button[title="Vehicle A"]').trigger('click')

        expect(modalHost.modal).toHaveBeenCalledWith('zz::vehicle-detail', { vehicleId: 42 }, expect.anything())
        expect(modalHost.modalRoute).not.toHaveBeenCalled()
    })

    it('renders a plain span when the relationLink has no target', () => {
        const { wrapper } = cellTable([{ kind: 'relationLink', action: 'openListRow', text: 'Vehicle A', target: null }])

        expect(wrapper.find('tbody button').exists()).toBe(false)
        expect(wrapper.find('span[title="Vehicle A"]').classes()).toContain('truncate')
    })

    it('calls the presented column method with the row id', async () => {
        const { wrapper, calls } = cellTable([{ kind: 'text', action: 'openListRowwiredelete', inputType: 'text', text: 'Plain Value' }])

        await wrapper.find('tbody input').trigger('click')

        expect(calls).toEqual([['openListRowwiredelete', '7']])
    })

    it('runs the presented row actions: a modal for the record or a list method', async () => {
        const { wrapper, calls } = cellTable(
            [
                {
                    kind: 'rowActions',
                    actions: [
                        { label: 'Edit', heroicon: null, confirm: null, target: { kind: 'route', route: 'zz.row.action', component: 'zz::row-detail', arguments: { modelId: '7' } } },
                        { label: 'Archive', heroicon: null, confirm: null, target: { kind: 'method', method: 'archivewiredelete1', params: ['7'] } },
                    ],
                },
            ],
            [column('action', { sortable: false })],
        )
        const item = (label: string) => wrapper.findAll('[role="menuitem"]').find((element) => element.text() === label)!

        await wrapper.find('button[aria-label="Actions"]').trigger('click')
        await item('Edit').trigger('click')
        await wrapper.find('button[aria-label="Actions"]').trigger('click')
        await item('Archive').trigger('click')

        expect(modalHost.modalRoute).toHaveBeenCalledWith('zz.row.action', { modelId: '7' }, expect.objectContaining({ fallbackComponent: 'zz::row-detail' }))
        expect(calls).toEqual([['archivewiredelete1', '7']])
    })
})

describe('one badge component in every mode', () => {
    const coloredText = { text: 'Child page', class: 'bg-green-100', prefix: '↳', prefixClass: '', icon: null, iconClass: 'text-gray-500', styled: true }

    it('renders the typed cells of the table through the badge component', () => {
        const { wrapper } = cellTable([
            { kind: 'badge', action: 'openListRow', text: 'Open label' },
            { kind: 'badgeWithText', action: 'openListRow', badgeWithText: { badge: 'Team A', variant: 'success', text: 'Bob' } },
            { kind: 'coloredText', action: 'openListRow', coloredText },
            { kind: 'relationBadge', action: 'openListRow', text: 'Zz Parity Tenant' },
        ])

        expect(wrapper.text()).toContain('Bob')
        expect(wrapper.text()).toContain('↳')
        expect(withClasses(wrapper, ['rounded-full', 'bg-green-100', 'text-green-800']).map((element) => element.textContent?.trim())).toEqual(['Team A'])
        expect(withClasses(wrapper, ['rounded-full', 'bg-gray-100', 'text-gray-700']).map((element) => element.textContent?.trim())).toEqual(['Open label', 'Zz Parity Tenant'])
        expect(withClasses(wrapper, ['truncate', 'rounded', 'px-2', 'bg-green-100']).map((element) => element.textContent?.trim())).toEqual(['Child page'])
    })

    it('renders the badge cells of the grid cards as small pills', () => {
        const { wrapper } = mountList(
            tableList({
                mode: 'grid',
                rows: [{ key: '1', position: 0, id: '1', preview: null, cells: [{ text: 'Alice', isBadge: false }, { text: 'Open label', isBadge: true }] }],
                grid: { class: 'grid-cols-1', filters: [], sortColumns: [] },
            }),
        )

        expect(withClasses(wrapper, ['rounded-full', 'text-[11px]', 'bg-gray-100']).map((element) => element.textContent?.trim())).toEqual(['Open label'])
    })

    it('renders the badge cells of the minimal widget list as small pills', () => {
        const { wrapper } = mountList(minimalList([{ position: 0, cells: [{ text: 'Team A Bob', isBadge: false }, { text: 'Open label', isBadge: true }] }]))

        expect(wrapper.find('table').exists()).toBe(true)
        expect(wrapper.text()).toContain('Team A Bob')
        expect(withClasses(wrapper, ['rounded-full', 'text-[11px]', 'bg-gray-100']).map((element) => element.textContent?.trim())).toEqual(['Open label'])
    })
})

describe('line numbers', () => {
    const rows = [
        { key: '1', position: 0, id: '1', cells: [{ kind: 'text', action: 'openListRow', text: 'Alice' }] },
        { key: '2', position: 1, id: '2', cells: [{ kind: 'text', action: 'openListRow', text: 'Bob' }] },
    ]

    it('renders a leading line-number column when the list shows line numbers', () => {
        const { wrapper } = mountList(tableList({ rows, showLineNumbers: true }))
        const numbers = wrapper.findAll('tbody td.select-none').map((td) => td.text())

        expect(numbers).toEqual(['1', '2'])
    })

    it('does not render line numbers otherwise', () => {
        const { wrapper } = mountList(tableList({ rows, showLineNumbers: false }))

        expect(wrapper.findAll('tbody td.select-none')).toHaveLength(0)
    })
})

describe('cell renderers', () => {
    const ZzSigned = defineComponent({
        props: { value: { type: null, default: null }, text: { type: String, default: '' }, row: { type: Object, default: () => ({}) }, column: { type: Object, default: () => ({}) } },
        setup(props) {
            return () =>
                h('span', { class: 'zz-cell', 'data-value': String(props.value), 'data-row': String(props.row.name), 'data-column': String(props.column.field) }, props.text)
        },
    })
    cells.register('zz-cells::signed', ZzSigned)

    const renderer = (overrides: Partial<CellRendererData> = {}): CellRendererData => ({
        key: 'zzSigned',
        view: 'zz-cells::signed',
        value: 12.5,
        text: '12,50',
        row: { id: 7, name: 'Gadget' },
        column: { field: 'amount', type: 'number', cell: 'zzSigned', align: 'right' },
        ...overrides,
    })

    it('renders a column through its registered cell renderer with value, formatted text, row and column', async () => {
        const { wrapper, calls } = cellTable([{ kind: 'number', action: 'openListRow', text: '12,50', renderer: renderer() }], [column('amount', { type: 'number', align: 'right' })])
        const cell = wrapper.find('.zz-cell')

        expect(cell.attributes()).toMatchObject({ 'data-value': '12.5', 'data-row': 'Gadget', 'data-column': 'amount' })
        expect(cell.text()).toBe('12,50')
        expect(cell.element.parentElement?.classList.contains('justify-end')).toBe(true)
        expect(wrapper.find('tbody input').exists()).toBe(false)

        await cell.trigger('click')

        expect(calls).toEqual([['openListRow', '7']])
    })

    it('falls back to the type rendering when the client has no renderer for the view', () => {
        const { wrapper } = cellTable(
            [{ kind: 'number', action: 'openListRow', text: '12,50', renderer: renderer({ key: 'zzMissingView', view: 'zz-cells::does-not-exist' }) }],
            [column('amount', { type: 'number', align: 'right' })],
        )

        expect(wrapper.find('.zz-cell').exists()).toBe(false)
        expect((wrapper.find('tbody input').element as HTMLInputElement).value).toBe('12,50')
    })

    it('renders the cell renderer in a minimal list too', () => {
        const { wrapper } = mountList(minimalList([{ position: 0, cells: [{ text: '3', isBadge: false, renderer: renderer({ value: 3, text: '3' }) }] }]))

        expect(wrapper.find('.zz-cell').attributes('data-row')).toBe('Gadget')
    })
})

describe('minimal list show more', () => {
    const rows = [{ position: 0, cells: [{ text: 'First', isBadge: false }] }]

    it('opens a show more route as $modalRoute without rewriting the url, the component as fallback', async () => {
        const { wrapper } = mountList(minimalList(rows, { route: 'zz.show.more', component: 'zz::tasks-list', arguments: { accountId: 9 } }))

        await wrapper.findAll('button').find((button) => button.text() === 'Show more')!.trigger('click')

        expect(modalHost.modalRoute).toHaveBeenCalledWith('zz.show.more', { accountId: 9 }, expect.objectContaining({ rewriteUrl: false, fallbackComponent: 'zz::tasks-list' }))
        expect(modalHost.modal).not.toHaveBeenCalled()
    })

    it('opens the component as $modal when no route is presented', async () => {
        const { wrapper } = mountList(minimalList(rows, { route: null, component: 'zz::tasks-list', arguments: { accountId: 9 } }))

        await wrapper.findAll('button').find((button) => button.text() === 'Show more')!.trigger('click')

        expect(modalHost.modal).toHaveBeenCalledWith('zz::tasks-list', { accountId: 9 }, expect.anything())
        expect(modalHost.modalRoute).not.toHaveBeenCalled()
    })

    it('renders no show more without a target', () => {
        const { wrapper } = mountList(minimalList(rows, null))

        expect(wrapper.text()).not.toContain('Show more')
    })
})

describe('summary row', () => {
    it('writes the presented totals into a table footer, aligned like their columns', () => {
        const { wrapper } = mountList(
            tableList({
                columns: [column('name'), column('amount', { type: 'number', align: 'right' })],
                showLineNumbers: true,
                summary: [
                    { text: null, alignRight: false },
                    { text: '1.234,5', alignRight: true },
                ],
            }),
        )
        const cells = wrapper.findAll('tfoot td')

        // Line-number column, then one cell per column.
        expect(cells.map((cell) => cell.text())).toEqual(['', '', '1.234,5'])
        expect(cells[2].classes()).toContain('text-right')
        expect(cells[1].classes()).not.toContain('text-right')
    })

    it('renders no footer without a summary', () => {
        const { wrapper } = mountList(tableList({ summary: null }))

        expect(wrapper.find('tfoot').exists()).toBe(false)
    })
})

describe('tab bar of a list host', () => {
    it('takes the top gap the list presents, an explicit prop winning', async () => {
        const { default: Tabs } = await import('../../resources/js/components/detail/Tabs.vue')
        const bar = (list: Partial<ListData>, props: Record<string, unknown> = {}) =>
            mountList(tableList(list), { component: Tabs, props, slots: { default: () => 'Tab' } }).wrapper.find('div').classes()

        expect(bar({ tabsTopPadding: true })).toContain('pt-6')
        expect(bar({ tabsTopPadding: false })).not.toContain('pt-6')
        expect(bar({ tabsTopPadding: true }, { topPadding: false })).not.toContain('pt-6')
    })
})
