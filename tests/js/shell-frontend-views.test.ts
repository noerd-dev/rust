import { describe, expect, it, vi } from 'vitest'
import { defineComponent, h, nextTick } from 'vue'
import { flushPromises, mount } from '@vue/test-utils'
import { setTranslations } from '../../resources/js/runtime/i18n'
import { createListContext } from '../../resources/js/components/list/context'
import { provideScreen } from '../../resources/js/composables/useScreen'
import DateDropdown from '../../resources/js/components/filters/DateDropdown.vue'
import RowActionMenu from '../../resources/js/components/table/RowActionMenu.vue'
import Tab from '../../resources/js/components/detail/Tab.vue'
import SetupLanguageSwitcher from '../../resources/js/views/setup-language-switcher.vue'
import TopBar from '../../resources/js/views/layout/top-bar.vue'
import TranslatableTextarea from '../../resources/js/fields/themes/default/translatable-textarea.vue'
import DefaultCurrency from '../../resources/js/fields/themes/default/input-currency.vue'
import CompactCurrency from '../../resources/js/fields/themes/compact/input-currency.vue'
import NumberedCurrency from '../../resources/js/fields/themes/numbered/input-currency.vue'
import Dropzone from '../../resources/js/views/dropzone.vue'
import { mountList, tableList, textRow } from './support/list-harness'
import { makeScreen, mountInScreen } from './support/screen'

/*
 | Ported from tests/Feature/FrontendViewsTest.php: the markup the frontend
 | relies on — keyboard reachability, labels, menus, focus rings and the
 | reader's language. The server half (positions, counts, targets, field
 | elements, translations) is asserted in the PHP test.
 */

vi.mock('../../resources/js/composables/upload-chunks', async (importOriginal) => ({
    ...(await importOriginal<typeof import('../../resources/js/composables/upload-chunks')>()),
    uploadFiles: vi.fn(() => Promise.reject(new Error('413'))),
}))

/** Mount `component` inside a list context of a screen, like a part of a list. */
function mountInList(component: unknown, props: Record<string, unknown>) {
    const screen = makeScreen({ listFilters: {}, selectedRecordIds: [] }, { list: tableList() })
    const call = vi.spyOn(screen, 'call').mockResolvedValue(undefined)
    vi.spyOn(screen, 'set').mockImplementation(() => undefined as never)
    const Host = defineComponent({
        setup() {
            provideScreen(screen)
            createListContext(screen)

            return () => h(component as never, props)
        },
    })

    return { wrapper: mount(Host, { attachTo: document.body }), call }
}

describe('list keyboard navigation', () => {
    it('hands the row count to the keyboard script and selects the clicked row by its position', async () => {
        const { wrapper } = mountList(tableList({ rows: [textRow('3', 0, ['A']), textRow('2', 1, ['B']), textRow('1', 2, ['C'])], rowCount: 3 }))

        expect(wrapper.find('[data-row-count="3"]').exists()).toBe(true)

        const rows = wrapper.findAll('tbody tr')
        await rows[2].trigger('click')
        await nextTick()

        expect(rows[2].classes()).toContain('bg-gray-100!')
        expect(rows[0].classes()).not.toContain('bg-gray-100!')
    })

    it('labels the selection checkboxes', () => {
        setTranslations({})
        const { wrapper } = mountList(tableList({ multiSelect: true }))

        expect(wrapper.find('input[aria-label="Select all rows on this page"]').exists()).toBe(true)
        expect(wrapper.find('input[aria-label="Select row 1"]').exists()).toBe(true)
    })
})

describe('menus and filters', () => {
    it('builds the row action menu on the shared action menu', async () => {
        const { wrapper, call } = mountInList(RowActionMenu, {
            rowId: '7',
            actions: [{ label: 'Archive', heroicon: null, confirm: null, target: { kind: 'method', method: 'archive', params: ['7'] } }],
        })
        const html = wrapper.html()

        expect(html).toContain('data-noerd-action-menu')
        expect(html).toContain('focus-within:opacity-100')
        expect(html).not.toContain('<title>')

        const trigger = wrapper.get('button[aria-haspopup="true"]')
        await trigger.trigger('click')
        expect(trigger.attributes('aria-expanded')).toBe('true')

        await wrapper.get('[role="menuitem"]').trigger('click')

        expect(call).toHaveBeenCalledWith('archive', '7')
        expect(trigger.attributes('aria-expanded')).toBe('false')
    })

    it('opens the date picker of a date filter by click and by Arrow Right, and consumes Escape only while open', async () => {
        const filter = { label: 'Created', column: 'created_at', kind: 'date', value: '', options: [{ value: 'today', label: 'Today' }], valueLabel: '', isCustomDate: false }
        const { wrapper } = mountInList(DateDropdown, { filter })
        const dateInput = () => document.body.querySelector('input[type="date"]') as HTMLInputElement
        const datePanel = () => dateInput().parentElement as HTMLElement
        const dateButton = () =>
            Array.from(document.body.querySelectorAll('button')).find((button) => button.textContent?.includes('Select date')) as HTMLButtonElement

        // Closed: Escape is left to the modal stack.
        const idle = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
        wrapper.get('button').element.dispatchEvent(idle)
        expect(idle.defaultPrevented).toBe(false)

        await wrapper.get('button').trigger('click')
        dateButton().click()
        await nextTick()
        expect(datePanel().style.display).not.toBe('none')

        // Escape closes the picker first and is consumed.
        const escape = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
        dateInput().dispatchEvent(escape)
        await nextTick()
        expect(escape.defaultPrevented).toBe(true)
        expect(datePanel().style.display).toBe('none')

        dateButton().dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true, cancelable: true }))
        await nextTick()
        expect(datePanel().style.display).not.toBe('none')

        wrapper.unmount()
    })
})

describe('form fields', () => {
    const screen = () => makeScreen({ model: { notes: { en: '' }, amount: null } })

    it('gives the translatable textarea the id its label points at', () => {
        const wrapper = mountInScreen(TranslatableTextarea, { field: { name: 'model.notes', label: 'Notes', type: 'translatableTextarea' } }, screen())

        expect(wrapper.find('textarea#model\\.notes').exists()).toBe(true)
        expect(wrapper.find('label').attributes('for')).toBe('model.notes')
    })

    it.each([
        ['default', DefaultCurrency],
        ['compact', CompactCurrency],
        ['numbered', NumberedCurrency],
    ])('marks a rejected currency input through aria-invalid styling (%s)', (_theme, component) => {
        const wrapper = mountInScreen(component, { field: { name: 'model.amount', label: 'Amount', type: 'currency' } }, screen())

        expect(wrapper.html()).toContain('aria-invalid:border-red-500')
    })

    it('shows one honest error text in the dropzone', async () => {
        setTranslations({})
        const wrapper = mountInScreen(
            Dropzone,
            {},
            makeScreen({ files: [], multiple: true }, { uploadChunk: { files: 20, bytes: 1_000_000 }, fileRows: [], unlimited: true, accept: null }),
        )
        const input = wrapper.get('input[type="file"]')
        Object.defineProperty(input.element, 'files', { value: [new File(['x'], 'a.txt')], configurable: true })
        await input.trigger('change')
        await flushPromises()

        expect(wrapper.text()).toContain('The upload failed. Please try again, or select fewer or smaller files.')
        expect(wrapper.html()).not.toContain('data-upload-refused')
    })
})

describe('tabs and switchers', () => {
    it('renders a component tab without a URL as a button', () => {
        const html = mount(Tab, { props: { component: 'zz::thing' }, slots: { default: 'Thing' } }).html()

        expect(html).toContain('<button')
        expect(html).toContain('type="button"')
        expect(html).not.toContain('<a')
        expect(html).toContain('focus-visible:ring-2')
    })

    it('renders an inline tab with a visible keyboard focus', () => {
        const html = mount(Tab, { props: { tabNumber: 1 }, slots: { default: 'One' } }).html()

        expect(html).toContain('focus-visible:ring-2')
        expect(html).not.toContain('focus-visible:outline-none')
    })

    it('switches the setup language with real buttons', () => {
        const wrapper = mountInScreen(
            SetupLanguageSwitcher,
            {},
            makeScreen({ languages: [{ code: 'de', name: 'Deutsch' }, { code: 'en', name: 'English' }] }, { selectedCode: 'de' }),
        )

        expect(wrapper.findAll('button[type="button"]')).toHaveLength(2)
        expect(wrapper.find('button[aria-label="English"]').exists()).toBe(true)
        expect(wrapper.find('a').exists()).toBe(false)
    })

    it('renders the top bar without nested controls or English tooltips', () => {
        setTranslations({ 'View setup': 'Setup anzeigen', 'Open user menu': 'Benutzermenü öffnen' })
        const wrapper = mountInScreen(
            TopBar,
            {},
            makeScreen({ topBarComponents: [] }, { hasNavigation: true, isAdmin: true, initials: 'ZZ', showProfile: true, profileUrl: '/noerd/user', setupUrl: '/noerd/setup', quickMenu: null, slots: [] }),
        )
        const html = wrapper.html()
        setTranslations({})

        expect(html).not.toContain('<title>')
        expect(html).not.toMatch(/<a\b[^>]*>\s*<button/)
        expect(html).toContain('aria-label="Setup anzeigen"')
        expect(html).toContain('Benutzermenü öffnen')
        expect(html).not.toContain('Open user menu')
    })
})
