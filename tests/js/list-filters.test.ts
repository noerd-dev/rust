import { afterEach, describe, expect, it } from 'vitest'
import type { ColumnFilterData } from '../../resources/js/components/list/types'
import { column, header, mountList, tableList } from './support/list-harness'

/*
 | The markup half of tests/Feature/ListFiltersTest.php and the rendering block
 | of NoerdListColumnFilterTest.php: the header picklist, the column funnels
 | with their popover and the active-filter chips.
 */

afterEach(() => {
    document.body.innerHTML = ''
})

const textFilter: ColumnFilterData = { kind: 'text', value: '', active: false, emptiness: null, options: [], placeholder: 'e.g. =value or text' }

describe('header filters', () => {
    it('offers the YAML filters in the filter row, bound to listFilters.{column}', async () => {
        const { wrapper, screen, calls } = mountList(
            tableList({
                header: header({
                    hasFilters: true,
                    filters: [{ label: 'Zz Status', column: 'status', kind: 'picklist', value: '', options: [{ value: 'open', label: 'Zz Open' }], valueLabel: '', isCustomDate: false }],
                }),
            }),
        )
        const select = wrapper.find('select')

        expect(select.findAll('option').map((option) => option.text())).toEqual(['Zz Status', 'Zz Open'])

        await select.setValue('open')

        // The write travels with the call that stores it: one round trip.
        expect(screen.set).toHaveBeenCalledWith('listFilters.status', 'open')
        expect(calls).toEqual([['storeActiveListFilters']])
    })
})

describe('column filters', () => {
    const columns = [column('name', { filter: textFilter }), column('custom_attributes.color', { label: 'Color' })]

    it('renders funnel buttons only for the columns the server made filterable', () => {
        const { wrapper } = mountList(tableList({ columns, rows: [] }))
        const headers = wrapper.findAll('thead th')

        expect(headers[0].find('button[title="Filter"]').exists()).toBe(true)
        expect(headers[1].find('button[title="Filter"]').exists()).toBe(false)
    })

    it('renders empty and not-empty buttons in the filter popover', async () => {
        const { wrapper, calls } = mountList(tableList({ columns, rows: [] }))

        await wrapper.find('button[title="Filter"]').trigger('click')

        const button = (label: string) => Array.from(document.body.querySelectorAll('button')).find((element) => element.textContent?.trim() === label) as HTMLButtonElement
        button('Empty').click()
        button('Not empty').click()

        expect(calls).toEqual([
            ['setColumnFilter', 'name', '='],
            ['setColumnFilter', 'name', '!='],
        ])
    })

    it('renders no funnel buttons when no column carries a filter (compact)', () => {
        const { wrapper } = mountList(tableList({ compact: true, header: null, columns: [column('name')], rows: [] }))

        expect(wrapper.find('button[title="Filter"]').exists()).toBe(false)
    })

    it('renders each active column filter chip exactly once, clearable', async () => {
        const { wrapper, calls } = mountList(tableList({ header: header({ hasFilters: true, chips: [{ field: 'name', label: 'Name', value: 'rot' }] }) }))
        const chips = wrapper.findAll('button[title="Clear filter"]')

        expect(chips).toHaveLength(1)
        expect(chips[0].element.parentElement?.textContent).toContain('rot')

        await chips[0].trigger('click')

        expect(calls).toEqual([['clearColumnFilter', 'name']])
    })
})
