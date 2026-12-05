import { afterEach, describe, expect, it } from 'vitest'
import { h, type Component } from 'vue'
import DisplayValue from '../../resources/js/components/detail/DisplayValue.vue'
import InputLabel from '../../resources/js/components/ui/InputLabel.vue'
import SelectOptions from '../../resources/js/components/detail/fields/SelectOptions.vue'
import DefaultInput from '../../resources/js/fields/themes/default/input.vue'
import CompactInput from '../../resources/js/fields/themes/compact/input.vue'
import NumberedInput from '../../resources/js/fields/themes/numbered/input.vue'
import DefaultPhone from '../../resources/js/fields/themes/default/phone.vue'
import DefaultEmail from '../../resources/js/fields/themes/default/email.vue'
import DefaultCheckbox from '../../resources/js/fields/themes/default/checkbox.vue'
import DefaultSelect from '../../resources/js/fields/themes/default/input-select.vue'
import DefaultTextarea from '../../resources/js/fields/themes/default/input-textarea.vue'
import DefaultButton from '../../resources/js/fields/themes/default/button.vue'
import DefaultTranslatableText from '../../resources/js/fields/themes/default/translatable-text.vue'
import CompactTranslatableText from '../../resources/js/fields/themes/compact/translatable-text.vue'
import NumberedTranslatableText from '../../resources/js/fields/themes/numbered/translatable-text.vue'
import NumberedRow from '../../resources/js/components/detail/NumberedRow.vue'
import { FIELD_CONTEXT_KEY } from '../../resources/js/components/ui/context'
import { makeScreen, mountInScreen } from './support/screen'

/**
 * The element markup of the detail fields the Blade tests asserted on the
 * rendered HTML (DisplayThemeTest, FieldHelpTextTest, FieldTypeRegistryRenderTest,
 * NumberInputStepTest, SelectOptionsRenderTest, ThemeTest, TranslatableFieldMarkerTest,
 * WriteDeniedReadonlyTest). The PHP tests assert what the server presents; these
 * assert how each element renders it.
 */
afterEach(() => {
    document.body.innerHTML = ''
})

function classesOf(element: Element): string[] {
    return Array.from(element.classList)
}

describe('display theme value', () => {
    it('dials the normalised number and keeps the written one as the link text', () => {
        const wrapper = mountInScreen(DisplayValue, { field: { label: 'Phone', resolved: { display: { format: 'phone', text: '09281 12345', phone: '0928112345' } } } })

        expect(wrapper.find('a').attributes('href')).toBe('tel:0928112345')
        expect(wrapper.find('a').text()).toBe('09281 12345')
    })

    it('renders a phone value without digits as plain text', () => {
        const wrapper = mountInScreen(DisplayValue, { field: { label: 'Phone', resolved: { display: { format: 'phone', text: 'on request', phone: '' } } } })

        expect(wrapper.find('a').exists()).toBe(false)
        expect(wrapper.text()).toContain('on request')
    })

    it('links an email and keeps the label column', () => {
        const wrapper = mountInScreen(DisplayValue, { field: { label: 'Email', resolved: { display: { format: 'email', text: 'erika@example.com', phone: '' } } } })

        expect(wrapper.find('a').attributes('href')).toBe('mailto:erika@example.com')
        expect(classesOf(wrapper.findAll('div')[1].element)).toEqual(expect.arrayContaining(['w-28', 'shrink-0', 'truncate']))
        expect(wrapper.find('input').exists()).toBe(false)
    })
})

describe('field labels', () => {
    it('renders a teleported tooltip for the help text of the field context', () => {
        const wrapper = mountInScreen(InputLabel, { value: 'Title' }, makeScreen(), {
            attachTo: document.body,
            global: { provide: { [FIELD_CONTEXT_KEY as symbol]: { helpText: 'What this field is for' } } },
        })

        const tooltip = document.body.querySelector('[role="tooltip"]')
        expect(tooltip).not.toBeNull()
        // Teleported to <body>, outside the label.
        expect(wrapper.element.contains(tooltip)).toBe(false)
        expect(tooltip?.textContent).toContain('What this field is for')
        wrapper.unmount()
    })

    it('renders no tooltip without help text', () => {
        const wrapper = mountInScreen(InputLabel, { value: 'Title' }, makeScreen(), { attachTo: document.body })

        expect(document.body.querySelector('[role="tooltip"]')).toBeNull()
        wrapper.unmount()
    })

    it('marks a translatable and a highlighted field with their affordances', () => {
        const wrapper = mountInScreen(InputLabel, { value: 'Title' }, makeScreen(), {
            attachTo: document.body,
            global: { provide: { [FIELD_CONTEXT_KEY as symbol]: { translatable: true, highlighted: true } } },
        })

        const tooltips = Array.from(document.body.querySelectorAll('[role="tooltip"]')).map((node) => node.textContent ?? '')
        expect(tooltips.some((text) => text.includes('This field is translatable.'))).toBe(true)
        expect(tooltips.some((text) => text.includes('This value was proposed for you. Check it before saving.'))).toBe(true)
        expect(wrapper.html()).toContain('text-sky-500')
        wrapper.unmount()
    })

    it('shows the help text of the field context next to a checkbox label', () => {
        const wrapper = mountInScreen(DefaultCheckbox, { field: { name: 'model.flag', label: 'Flag', type: 'checkbox' } }, makeScreen({ model: {} }), {
            attachTo: document.body,
            global: { provide: { [FIELD_CONTEXT_KEY as symbol]: { helpText: 'Explain' } } },
        })

        expect(document.body.querySelector('[role="tooltip"]')?.textContent).toContain('Explain')
        wrapper.unmount()
    })
})

describe('inputs', () => {
    const numberField = { name: 'model.rate', label: 'Rate', type: 'number', number: 1, resolved: { step: '0.01' } }

    it.each([
        ['default', DefaultInput],
        ['compact', CompactInput],
        ['numbered', NumberedInput],
    ] as Array<[string, Component]>)('binds the step of a number field in the %s theme', (_theme, component) => {
        const wrapper = mountInScreen(component, { field: numberField }, makeScreen({ model: { rate: 19 } }))
        const input = wrapper.find('input')

        expect(input.attributes('type')).toBe('number')
        expect(input.attributes('step')).toBe('0.01')
    })

    it('renders no step without one', () => {
        const wrapper = mountInScreen(DefaultInput, { field: { name: 'model.code', label: 'Code', type: 'text', resolved: { step: null } } }, makeScreen({ model: {} }))

        expect(wrapper.find('input').attributes('step')).toBeUndefined()
    })

    it('puts the compact label left of the control', () => {
        const wrapper = mountInScreen(CompactInput, { field: { name: 'model.title', label: 'Title', type: 'text' } }, makeScreen({ model: {} }))

        expect(classesOf(wrapper.find('label').element)).toEqual(expect.arrayContaining(['w-36', 'shrink-0', 'truncate']))
        expect(classesOf(wrapper.find('input').element)).toEqual(expect.arrayContaining(['h-7', 'rounded-sm']))
    })

    it('renders the numbered row chrome with the number cell', () => {
        const wrapper = mountInScreen(NumberedRow, { field: { name: 'model.title', label: 'Title', number: 21 } })

        expect(classesOf(wrapper.element)).toContain('bg-zinc-100')
        const numberCell = wrapper.find('.tabular-nums')
        expect(numberCell.text()).toBe('21')
        expect(wrapper.find('label').attributes('for')).toBe('model.title')
        expect(classesOf(wrapper.find('label').element)).toEqual(expect.arrayContaining(['text-right', 'truncate']))
    })

    it('renders phone and email inputs with their call and mail links', () => {
        const screen = makeScreen({ model: { phone: '+49 171 / 123', email: 'a@b.test' } })
        const phone = mountInScreen(DefaultPhone, { field: { name: 'model.phone', label: 'Phone', type: 'phone' } }, screen)
        const email = mountInScreen(DefaultEmail, { field: { name: 'model.email', label: 'Email', type: 'email' } }, screen)

        expect(phone.find('input').attributes('type')).toBe('tel')
        expect(phone.find('a').attributes('href')).toBe('tel:+49171123')
        expect(email.find('input').attributes('type')).toBe('email')
        expect(email.find('a').attributes('href')).toBe('mailto:a@b.test')
    })

    it('keeps the call link on a readonly phone field', () => {
        const wrapper = mountInScreen(DefaultPhone, { field: { name: 'model.roPhone', label: 'RO', type: 'phone', readonly: true } }, makeScreen({ model: { roPhone: '0928' } }))

        expect(wrapper.find('input').attributes('readonly')).toBeDefined()
        expect(wrapper.find('a').attributes('href')).toBe('tel:0928')
    })
})

describe('select options', () => {
    const options = [
        { value: 'alpha', label: 'Alpha' },
        { value: 'beta', label: 'Beta' },
    ]
    const render = (props: Record<string, unknown>) => mountInScreen({ render: () => h('select', [h(SelectOptions, props)]) }, {}).findAll('option').map((option) => [option.attributes('value'), option.text()])

    it('renders an empty leading option while the value is null', () => {
        expect(render({ options, value: null })[0]).toEqual(['', ''])
    })

    it('renders no empty option once the value matches', () => {
        expect(render({ options, value: 'beta' })).toEqual([
            ['alpha', 'Alpha'],
            ['beta', 'Beta'],
        ])
    })

    it('renders the placeholder as the empty option', () => {
        expect(render({ options, value: null, placeholder: 'Please choose' })[0]).toEqual(['', 'Please choose'])
    })

    it('lists a value that matches no option', () => {
        expect(render({ options, value: 'gamma' })[0]).toEqual(['gamma', 'gamma'])
    })

    it('submits the untranslated value of a plain string option', () => {
        expect(render({ options: ['Zz Draft'], value: 'Zz Draft' })).toEqual([['Zz Draft', 'Zz Draft']])
    })
})

describe('translatable fields', () => {
    it.each([
        ['default', DefaultTranslatableText, ['border-sky-300', 'rounded-lg']],
        ['compact', CompactTranslatableText, ['border-sky-300', 'rounded-sm', 'h-7']],
        ['numbered', NumberedTranslatableText, ['border-sky-400', 'rounded-none', 'h-9']],
    ] as Array<[string, Component, string[]]>)('frames the field in blue in the %s theme', (_theme, component, classes) => {
        const wrapper = mountInScreen(component, { field: { name: 'model.title', label: 'Title', type: 'translatableText', number: 1 } }, makeScreen({ model: {} }))

        expect(classesOf(wrapper.find('input').element)).toEqual(expect.arrayContaining(classes))
    })
})

describe('readonly fields', () => {
    it('renders every control inert when the field is readonly', () => {
        const screen = makeScreen({ model: {} })
        const readonly = { readonly: true, label: 'X' }

        expect(mountInScreen(DefaultInput, { field: { ...readonly, name: 'model.title', type: 'text' } }, screen).find('input').attributes('readonly')).toBeDefined()
        expect(mountInScreen(DefaultSelect, { field: { ...readonly, name: 'model.status', type: 'select', options: [] } }, screen).find('select').attributes('disabled')).toBeDefined()
        expect(mountInScreen(DefaultTextarea, { field: { ...readonly, name: 'model.notes', type: 'textarea' } }, screen).find('textarea').attributes('readonly')).toBeDefined()
        expect(mountInScreen(DefaultCheckbox, { field: { ...readonly, name: 'model.active', type: 'checkbox' } }, screen).find('input').attributes('disabled')).toBeDefined()
        expect(mountInScreen(DefaultButton, { field: { ...readonly, name: 'doSomething', type: 'button', resolved: { method: '' } } }, screen).find('button').attributes('disabled')).toBeDefined()
    })

    it('renders an editable button that calls the presented method', () => {
        const wrapper = mountInScreen(DefaultButton, { field: { name: 'doSomething', label: 'Do', type: 'button', resolved: { method: 'doSomething' } } }, makeScreen())

        expect(wrapper.find('button').attributes('disabled')).toBeUndefined()
    })
})
