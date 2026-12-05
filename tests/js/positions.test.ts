import { describe, expect, it } from 'vitest'
import { h } from 'vue'
import Table from '../../resources/js/components/detail/positions/Table.vue'
import Row from '../../resources/js/components/detail/positions/Row.vue'
import Cells from '../../resources/js/components/detail/positions/Cells.vue'
import Totals from '../../resources/js/components/detail/positions/Totals.vue'
import { DEFAULT_POSITION_THEME, POSITION_CONTEXT_KEY, type PositionCell } from '../../resources/js/components/detail/positions/types'
import { makeScreen, mountInScreen } from './support/screen'

/**
 * The position components (PositionsThemeTest, PositionColumnsTest asserted
 * this markup on the Blade output). The theme values come from the server
 * (PositionTheme::values()), from the row screen or from the host page's
 * chrome (`page.positions`, provided by DetailPage).
 */
const numbered = { ...DEFAULT_POSITION_THEME, name: 'numbered', numbersRows: true, rowClasses: 'w-full bg-zinc-100', tableClasses: 'w-full border-separate border-spacing-y-1' }

describe('position table and rows', () => {
    it('numbers the rows and adds the # header only in a numbering theme', () => {
        const render = (theme: typeof numbered) =>
            mountInScreen({ render: () => h(Table, { theme, columns: [{ field: 'name', label: 'Name' }] }, () => [1, 2].map((number) => h(Row, { theme, number, colspan: 3 }, { default: () => h('td', 'x'), details: () => h('span', `details-${number}`) }))) }, {})

        const numberedTable = render(numbered)
        expect(numberedTable.findAll('th').filter((th) => th.text() === '#')).toHaveLength(1)
        expect(numberedTable.findAll('td.tabular-nums').map((td) => td.text())).toEqual(['1', '2'])
        expect(numberedTable.find('tbody tr').classes()).toContain('bg-zinc-100')
        expect(numberedTable.find('td[colspan]').attributes('colspan')).toBe('4')

        const plain = render(DEFAULT_POSITION_THEME)
        expect(plain.findAll('th').filter((th) => th.text() === '#')).toHaveLength(0)
        expect(plain.find('.tabular-nums').exists()).toBe(false)
        expect(plain.find('td[colspan]').attributes('colspan')).toBe('3')
    })

    it('follows the theme of the host page without a theme prop', () => {
        const wrapper = mountInScreen(Row, { number: 7, colspan: 2 }, makeScreen(), {
            global: { provide: { [POSITION_CONTEXT_KEY as symbol]: { theme: numbered, currency: 'CHF', locale: 'de-CH' } } },
        })

        expect(wrapper.find('td.tabular-nums').text()).toBe('7')
    })
})

describe('position cells', () => {
    const cell = (overrides: Partial<PositionCell>): PositionCell => ({
        field: 'x', type: 'text', width: 'w-32', editable: true, change: null, step: null, placeholder: '', options: [], isArray: false, display: null, ...overrides,
    })

    it('renders editable, readonly, array and select cells', () => {
        const screen = makeScreen({ row: { comment: 'ring twice', total: 19, wishes: ['a'], unit: null } }, {
            positionTheme: DEFAULT_POSITION_THEME,
            positionCells: [
                cell({ field: 'comment' }),
                cell({ field: 'total', type: 'number', editable: false }),
                cell({ field: 'wishes', isArray: true, display: 'no onions, extra cheese' }),
                cell({ field: 'unit', type: 'select', placeholder: '-', options: [{ value: 'kg', label: 'Kilogram' }] }),
            ],
        })
        const wrapper = mountInScreen({ render: () => h('table', [h('tbody', [h('tr', [h(Cells)])])]) }, {}, screen)

        const inputs = wrapper.findAll('input')
        expect(inputs).toHaveLength(2)
        expect(inputs[0].attributes('disabled')).toBeUndefined()
        expect(inputs[1].attributes('disabled')).toBeDefined()
        expect(wrapper.text()).toContain('no onions, extra cheese')
        expect(wrapper.findAll('option').map((option) => [option.attributes('value'), option.text()])).toEqual([
            ['', '-'],
            ['kg', 'Kilogram'],
        ])
    })
})

describe('position totals', () => {
    it('renders both accepted tax shapes identically in the presented locale and currency', () => {
        const render = (taxes: Record<string, unknown> | unknown[]) =>
            mountInScreen(Totals, { net: 100, gross: 119, taxes }, makeScreen(), {
                global: { provide: { [POSITION_CONTEXT_KEY as symbol]: { theme: DEFAULT_POSITION_THEME, currency: 'EUR', locale: 'de-DE' } } },
            }).text()

        const fromList = render([{ tax_rate: 19, tax_total: 4.2 }])
        expect(fromList).toBe(render({ '19': 4.2 }))
        expect(fromList).toContain('4,20')
        expect(fromList).toContain('€')
    })

    it('formats in the tenant currency the host page presents', () => {
        const text = mountInScreen(Totals, { net: 10, gross: 10 }, makeScreen(), {
            global: { provide: { [POSITION_CONTEXT_KEY as symbol]: { theme: DEFAULT_POSITION_THEME, currency: 'CHF', locale: 'de-CH' } } },
        }).text()

        expect(text).toContain('CHF')
        expect(text).not.toContain('€')
    })
})
