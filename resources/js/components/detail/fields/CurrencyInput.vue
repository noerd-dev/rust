<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { __ } from '../../../runtime/i18n'
import { useScreen } from '../../../composables/useScreen'
import { useDetailForm } from '../../../composables/useDetailForm'
import { editableCurrency, formatCurrency, normalizeCurrencyValue, parseCurrency } from '../../../composables/currency'

/**
 * The input of every theme's input-currency (noerdCurrency): the bound value
 * stays a plain number — or null. The field shows it with the tenant's
 * separators and accepts either notation; what cannot be read without
 * guessing is rejected (aria-invalid) and the bound value stays as it was.
 * Only a changed amount is written, deferred like every field write.
 */
const props = withDefaults(
    defineProps<{
        name: string
        readonly?: boolean
        placeholder?: string | null
        inputClass: string
        /** Padding classes when the symbol sits before / after the figure. */
        beforePadding: string
        afterPadding: string
        symbolBeforeClass: string
        symbolAfterClass: string
    }>(),
    { readonly: false, placeholder: null },
)

const screen = useScreen()
const form = useDetailForm()
const input = ref<HTMLInputElement | null>(null)
const rawValue = ref<number | null>(normalizeCurrencyValue(screen.get(props.name)))
const invalid = ref(false)

const currency = computed(() => form.value.currency)

function showFormatted(): void {
    if (input.value) {
        input.value.value = formatCurrency(rawValue.value, currency.value.decimal_separator, currency.value.thousands_separator)
    }
}

onMounted(() => void nextTick(showFormatted))

// A value the SERVER changes after mount (figures derived on save) is written
// into the input by hand; never overwrite what the reader is typing right now.
watch(
    () => screen.get(props.name),
    (value) => {
        const next = normalizeCurrencyValue(value)
        if (next === rawValue.value || document.activeElement === input.value) {
            return
        }
        rawValue.value = next
        showFormatted()
    },
)

watch(currency, showFormatted)

function onFocus(event: FocusEvent): void {
    const target = event.target as HTMLInputElement
    // A rejected input stays as the reader typed it, so it can be fixed.
    if (!invalid.value) {
        target.value = editableCurrency(rawValue.value, currency.value.decimal_separator)
    }
    void nextTick(() => target.select())
}

function onBlur(event: FocusEvent): void {
    const parsed = parseCurrency((event.target as HTMLInputElement).value, currency.value.decimal_separator)

    if (!parsed.valid) {
        invalid.value = true

        return
    }

    invalid.value = false

    if (parsed.value !== rawValue.value) {
        rawValue.value = parsed.value
        screen.set(props.name, parsed.value)
    }

    showFormatted()
}
</script>

<template>
    <div class="relative">
        <span v-if="currency.symbol_position === 'before'" :class="symbolBeforeClass">{{ currency.symbol }}</span>
        <input
            ref="input"
            :readonly="readonly"
            autocomplete="off"
            :placeholder="placeholder ? __(placeholder) : undefined"
            :class="[inputClass, currency.symbol_position === 'before' ? beforePadding : afterPadding]"
            type="text"
            inputmode="decimal"
            :id="name"
            :name="name"
            :aria-invalid="invalid ? 'true' : undefined"
            @focus="onFocus"
            @blur="onBlur"
        />
        <span v-if="currency.symbol_position === 'after'" :class="symbolAfterClass">{{ currency.symbol }}</span>
    </div>
</template>
