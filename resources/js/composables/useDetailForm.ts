import { computed, inject, provide, type ComputedRef, type InjectionKey, type WritableComputedRef } from 'vue'
import { useScreen } from './useScreen'
import { writeModel } from './useModel'
import type { CurrencyConfig, FieldConfig } from '../components/detail/types'

/**
 * Form-wide render data the element components need from server
 * singletons (CurrencyHelper, SetupLanguage::selectedCode()), provided by the
 * detail block for every field below it.
 */
export interface DetailFormContext {
    currency: CurrencyConfig
    language: string | null
}

const DEFAULT_CURRENCY: CurrencyConfig = {
    code: 'EUR',
    symbol: '€',
    decimal_separator: ',',
    thousands_separator: '.',
    symbol_position: 'after',
}

export const DETAIL_FORM_KEY: InjectionKey<ComputedRef<DetailFormContext>> = Symbol.for('noerd.detail.form')

export function provideDetailForm(context: ComputedRef<DetailFormContext>): void {
    provide(DETAIL_FORM_KEY, context)
}

export function useDetailForm(): ComputedRef<DetailFormContext> {
    return inject(
        DETAIL_FORM_KEY,
        computed(() => ({ currency: DEFAULT_CURRENCY, language: null })),
    )
}

/** How long a live field waits after the last keystroke before it syncs. */
export const LIVE_DEBOUNCE = 150

/**
 * The binding of a YAML field: its screen path (sent live, debounced, when
 * the field says `live: true`), its validation messages and the props
 * every element template derives from the field array.
 */
export function useField(props: { field: FieldConfig }, path?: () => string) {
    const screen = useScreen()
    const name = computed(() => props.field.name ?? '')
    const bindPath = computed(() => (path ? path() : name.value))

    const model: WritableComputedRef<any> = computed({
        get: () => (bindPath.value ? screen.get(bindPath.value) : undefined),
        set: (value) => {
            if (!bindPath.value) {
                return
            }
            writeModel(screen, bindPath.value, value, props.field.live ? { live: true, debounce: LIVE_DEBOUNCE } : {})
        },
    })

    return {
        screen,
        name,
        model,
        label: computed(() => props.field.label ?? ''),
        required: computed(() => !!props.field.required),
        readonly: computed(() => !!props.field.readonly),
        placeholder: computed(() => props.field.placeholder ?? null),
        live: computed(() => !!props.field.live),
        /** `$errors->get($name)` */
        errors: computed(() => screen.errors.value[name.value] ?? []),
        resolved: computed(() => props.field.resolved ?? {}),
    }
}
