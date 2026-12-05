import { afterEach, describe, expect, it } from 'vitest'
import type { ColumnFilterData, GridCard, GridControlsData, ListData } from '../../resources/js/components/list/types'
import { column, mountList, tableList, withClasses } from './support/list-harness'

/*
 | The markup half of tests/Components/ListGridModeTest.php: the cards and the
 | control bar ListGrid.vue / ListGridControls.vue draw from the presented grid.
 */

afterEach(() => {
    document.body.innerHTML = ''
})

const textFilter = (overrides: Partial<ColumnFilterData> = {}): ColumnFilterData => ({
    kind: 'text',
    value: '',
    active: false,
    emptiness: null,
    options: [],
    placeholder: 'e.g. =value or text',
    ...overrides,
})

function card(id: string, position: number, cells: GridCard['cells'], preview: GridCard['preview'] = null): GridCard {
    return { key: id, position, id, preview, cells }
}

function gridList(overrides: Partial<ListData> = {}, grid: Partial<GridControlsData> = {}): ListData {
    return tableList({
        mode: 'grid',
        columns: [column('name'), column('city')],
        rows: [card('1', 0, [{ text: 'Alice', isBadge: false }, { text: 'Berlin', isBadge: false }]), card('2', 1, [{ text: 'Bob', isBadge: false }])],
        grid: { class: 'grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4', filters: [], sortColumns: [], ...grid },
        ...overrides,
    })
}

describe('grid cards', () => {
    it('renders cards instead of a table and opens the record on a click', async () => {
        const { wrapper, calls } = mountList(gridList())

        expect(wrapper.find('table').exists()).toBe(false)
        expect(wrapper.find('thead').exists()).toBe(false)

        await wrapper.findAll('button').find((button) => button.text().includes('Alice'))!.trigger('click')

        expect(calls).toEqual([['openListRow', '1']])
    })

    it('renders the presented grid classes on the card grid', () => {
        const { wrapper } = mountList(gridList({}, { class: 'grid-cols-1 sm:grid-cols-2 lg:grid-cols-3' }))

        expect(withClasses(wrapper, ['grid', 'lg:grid-cols-3'])).toHaveLength(1)
    })

    it('renders the first cell as the card title and the rest as secondary lines', () => {
        const { wrapper } = mountList(gridList())
        const title = withClasses(wrapper, ['font-medium']).find((element) => element.textContent?.trim() === 'Alice')
        const secondary = withClasses(wrapper, ['text-sm', 'text-gray-500']).map((element) => element.textContent?.trim())

        expect(title).toBeDefined()
        expect(secondary).toEqual(['Berlin'])
        // No empty secondary line for Bob's missing city.
        expect(secondary).not.toContain('')
    })

    it('renders badge cells as pills instead of plain text', () => {
        const { wrapper } = mountList(gridList({ rows: [card('1', 0, [{ text: 'Alice', isBadge: false }, { text: 'Draft label', isBadge: true }])] }))
        const pill = withClasses(wrapper, ['rounded-full'])

        expect(pill).toHaveLength(1)
        expect(pill[0].textContent?.trim()).toBe('Draft label')
    })

    it('renders the empty state when the grid has no rows', () => {
        const { wrapper } = mountList(gridList({ rows: [], rowCount: 0 }))

        expect(wrapper.text()).toContain('No entries yet')
    })

    it('renders per-card checkboxes wired to toggleRecordSelection in multi-select mode', async () => {
        const { wrapper, calls } = mountList(gridList({ multiSelect: true }))
        const checkboxes = wrapper.findAll('input[type="checkbox"]')

        expect(checkboxes).toHaveLength(2)

        await checkboxes[0].trigger('click')

        expect(calls).toEqual([['toggleRecordSelection', '1']])
    })

    it('renders a preview url as the picture on top of the card, never as its title', () => {
        const preview = { url: '/thumbs/zz-receipt.jpg', icon: null, class: 'bg-gray-100 text-gray-500', label: '' }
        const { wrapper } = mountList(gridList({ rows: [card('1', 0, [{ text: 'Alice', isBadge: false }], preview)] }))

        expect(wrapper.find('img').attributes('src')).toBe('/thumbs/zz-receipt.jpg')
        expect(withClasses(wrapper, ['font-medium']).map((element) => element.textContent?.trim())).toEqual(['Alice'])
        expect(wrapper.text()).not.toContain('/thumbs/zz-receipt.jpg')
    })

    it('renders a preview without url as an icon tile with its label', () => {
        const preview = { url: null, icon: 'document-text', class: 'bg-red-50 text-red-600', label: 'pdf' }
        const { wrapper } = mountList(gridList({ rows: [card('1', 0, [{ text: 'Alice', isBadge: false }], preview)] }))

        expect(withClasses(wrapper, ['bg-red-50', 'text-red-600', 'aspect-[4/3]'])).toHaveLength(1)
        expect(wrapper.text()).toContain('pdf')
        expect(wrapper.find('img').exists()).toBe(false)
    })

    it('renders no picture for an empty preview value', () => {
        const { wrapper } = mountList(gridList({ rows: [card('1', 0, [{ text: 'Alice', isBadge: false }], null)] }))

        expect(wrapper.find('img').exists()).toBe(false)
        expect(withClasses(wrapper, ['aspect-[4/3]'])).toHaveLength(0)
    })
})

describe('grid control bar', () => {
    const filters = [
        { field: 'name', label: 'Name', filter: textFilter() },
        { field: 'email', label: 'Email', filter: textFilter() },
    ]
    const sortColumns = [
        { field: 'name', label: 'Name' },
        { field: 'email', label: 'Email' },
    ]

    it('renders a labeled funnel button per presented filter above the cards', () => {
        const { wrapper } = mountList(gridList({}, { filters }))
        const labels = wrapper.findAll('button[title="Filter"]').map((button) => button.find('span').text())

        expect(labels).toEqual(['Name', 'Email'])
    })

    it('renders no control bar when nothing is presented (a compact grid)', () => {
        const { wrapper } = mountList(gridList({ compact: true }))

        expect(wrapper.find('button[title="Filter"]').exists()).toBe(false)
        expect(wrapper.find('button[title="Sort by"]').exists()).toBe(false)
        expect(wrapper.findAll('button').length).toBe(2)
    })

    it('marks the funnel button of an active grid filter', () => {
        const { wrapper } = mountList(gridList({}, { filters: [{ field: 'name', label: 'Name', filter: textFilter({ value: 'rot', active: true }) }, filters[1]] }))
        const [name, email] = wrapper.findAll('button[title="Filter"]')

        expect(name.classes()).toContain('border-brand-primary')
        expect(email.classes()).not.toContain('border-brand-primary')
    })

    it('sorts by the presented columns and sets the direction from the sort dropdown', async () => {
        const { wrapper, calls } = mountList(gridList({}, { sortColumns }))

        await wrapper.find('button[title="Sort by"]').trigger('click')

        const item = (label: string) => wrapper.findAll('button, a').find((element) => element.text().trim() === label)!
        expect(item('Name')).toBeDefined()
        await item('Email').trigger('click')
        await wrapper.find('button[title="Sort by"]').trigger('click')
        await item('Ascending').trigger('click')
        await wrapper.find('button[title="Sort by"]').trigger('click')
        await item('Descending').trigger('click')

        expect(calls).toEqual([['sortBy', 'email'], ['setSortDirection', true], ['setSortDirection', false]])
    })

    it('names the active sort column on the grid sort trigger', () => {
        const { wrapper } = mountList(gridList({ sortField: 'email', sortAsc: true }, { sortColumns }))

        expect(wrapper.find('button[title="Sort by"]').text()).toBe('Sort by: Email')
    })

    it('renders no grid sort dropdown when no column is sortable', () => {
        const { wrapper } = mountList(gridList({}, { filters }))

        expect(wrapper.find('button[title="Sort by"]').exists()).toBe(false)
    })
})

describe('preview in the table', () => {
    it('renders a preview column as a small picture in the table', () => {
        const preview = { url: '/thumbs/zz-receipt.jpg', icon: null, class: 'bg-gray-100 text-gray-500', label: '' }
        const { wrapper } = mountList(
            tableList({
                columns: [column('picture', { type: 'preview', sortable: false }), column('name')],
                rows: [{ key: '1', position: 0, id: '1', cells: [{ kind: 'preview', action: 'openListRow', preview }, { kind: 'text', action: 'openListRow', text: 'Alice' }] }],
            }),
        )

        expect(wrapper.find('table img').attributes('src')).toBe('/thumbs/zz-receipt.jpg')
        // Only the sortable column carries a sort button.
        expect(wrapper.findAll('thead button').map((button) => button.text())).toEqual(['Name'])
    })
})
