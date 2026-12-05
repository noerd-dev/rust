import { afterEach, describe, expect, it } from 'vitest'
import { header, mountList, pagination, tableList, textRow } from './support/list-harness'

/*
 | The markup half of tests/Components/ListPaginationTest.php: one nav
 | component ("1-1 of 3" + icon-only previous/next) in the header's filter row
 | AND in the footer, plus the footer-only rows-per-page select.
 */

afterEach(() => {
    document.body.innerHTML = ''
})

function paged(overrides: Parameters<typeof pagination>[0] = {}) {
    return mountList(tableList({ header: header(), pagination: pagination(overrides) }))
}

function navs(root: Element): Element[] {
    // The innermost element holding the summary and both buttons: ListPaginationNav's root.
    return Array.from(root.querySelectorAll('button[aria-label="Previous"]')).map((button) => button.parentElement!)
}

function filterRow(root: Element): Element {
    return Array.from(root.querySelectorAll('div')).find((element) => ['border-b', 'px-6', 'py-2'].every((name) => element.classList.contains(name)))!
}

describe('pagination nav', () => {
    it('renders the same summary and page buttons in the filter row and in the footer', () => {
        const { wrapper } = paged()
        const html = wrapper.html()

        expect(html.split('1-1 of 3')).toHaveLength(3)
        expect(wrapper.findAll('button[aria-label="Previous"]')).toHaveLength(2)
        expect(wrapper.findAll('button[aria-label="Next"]')).toHaveLength(2)
        expect(html).not.toContain('Showing')
        expect(html).not.toContain('results')
        // Icon-only buttons: labelled through aria-label, never an sr-only span.
        expect(wrapper.find('.sr-only').exists()).toBe(false)

        // Byte-identical markup: the two copies come from one component.
        const [top, footer] = navs(wrapper.element)
        expect(top.outerHTML).toBe(footer.outerHTML)
    })

    it('shows the nav in the filter row above the table and only in the footer below it', () => {
        const { wrapper } = paged()
        const [top, footer] = navs(wrapper.element)
        const table = wrapper.find('table').element

        expect(filterRow(wrapper.element).contains(top)).toBe(true)
        expect(top.compareDocumentPosition(table) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
        expect(table.compareDocumentPosition(footer) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
    })

    it('hides the nav while the list is empty but keeps the filter row', () => {
        const { wrapper } = mountList(
            tableList({ rows: [], rowCount: 0, header: header(), pagination: pagination({ total: 0, count: 0, from: null, to: null, hasMorePages: false, summary: '0-0 of 0' }) }),
        )

        expect(filterRow(wrapper.element)).toBeDefined()
        expect(wrapper.find('input[placeholder="Search"]').exists()).toBe(true)
        expect(wrapper.find('button[aria-label="Previous"]').exists()).toBe(false)
    })

    it('disables the previous button on the first page and the next button on the last', () => {
        const state = (wrapper: ReturnType<typeof paged>['wrapper']) =>
            wrapper.findAll('button[aria-label="Previous"], button[aria-label="Next"]').map((button) => [button.attributes('aria-label'), button.attributes('disabled') !== undefined])

        expect(state(paged({ onFirstPage: true, hasMorePages: true }).wrapper)).toEqual([
            ['Previous', true], ['Next', false],
            ['Previous', true], ['Next', false],
        ])
        document.body.innerHTML = ''
        expect(state(paged({ onFirstPage: false, hasMorePages: true }).wrapper)).toEqual([
            ['Previous', false], ['Next', false],
            ['Previous', false], ['Next', false],
        ])
        document.body.innerHTML = ''
        expect(state(paged({ onFirstPage: false, hasMorePages: false }).wrapper)).toEqual([
            ['Previous', false], ['Next', true],
            ['Previous', false], ['Next', true],
        ])
    })

    it('pages through the named paginator', async () => {
        const { wrapper, calls } = paged({ onFirstPage: false })

        await wrapper.findAll('button[aria-label="Next"]')[0].trigger('click')
        await wrapper.findAll('button[aria-label="Previous"]')[1].trigger('click')

        expect(calls).toEqual([
            ['nextPage', 'page'],
            ['previousPage', 'page'],
        ])
    })

    it('offers a labelled rows-per-page select in the footer only', async () => {
        const { wrapper, screen } = mountList(tableList({ rows: [textRow('1', 0, ['Alice'])], header: header(), pagination: pagination() }))
        const selects = wrapper.findAll('select')

        expect(selects).toHaveLength(1)
        expect(selects[0].element.closest('label')?.textContent).toContain('Rows per page')
        expect(selects[0].findAll('option').map((option) => option.attributes('value'))).toEqual(['10', '25', '50', '100', '200'])

        await selects[0].setValue('25')
        expect(screen.set).toHaveBeenCalledWith('perPage', 25, { live: true })
    })
})
