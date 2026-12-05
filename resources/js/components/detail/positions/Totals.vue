<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../../runtime/i18n'
import { usePositionContext, usePositionTheme, type PositionTheme } from './types'

/**
 * Net, one row per tax rate, gross. `taxes` takes
 * a rate => amount map ({'19': 4.2}) or a list of rows
 * ([{tax_rate: 19, tax_total: 4.2}]).
 */
const props = withDefaults(
    defineProps<{
        theme?: Partial<PositionTheme> | null
        net?: number | string | null
        gross?: number | string | null
        taxes?: Record<string, unknown> | unknown[]
        /** ISO currency code; defaults to the tenant's currency setting the host page presents. */
        currency?: string | null
        /** Defaults to the format locale the host page presents, then the page language. */
        locale?: string | null
    }>(),
    { theme: null, net: 0, gross: 0, taxes: () => [], currency: null, locale: null },
)

const context = usePositionContext()
const hostTheme = usePositionTheme(() => props.theme)
const resolved = computed(() => hostTheme())
const currency = computed(() => props.currency ?? context()?.currency ?? 'EUR')
const locale = computed(() => props.locale ?? context()?.locale ?? (document.documentElement.lang || undefined))

const taxRows = computed(() =>
    Object.entries(props.taxes ?? {}).map(([key, value]) =>
        value !== null && typeof value === 'object'
            ? { rate: (value as Record<string, unknown>).tax_rate ?? key, total: (value as Record<string, unknown>).tax_total ?? 0 }
            : { rate: key, total: value },
    ),
)

function money(value: unknown): string {
    return new Intl.NumberFormat(locale.value, { style: 'currency', currency: currency.value }).format(Number(value ?? 0) || 0)
}

function percent(value: unknown): string {
    return new Intl.NumberFormat(locale.value, { style: 'percent', maximumFractionDigits: 2 }).format((Number(value ?? 0) || 0) / 100)
}
</script>

<template>
    <div>
        <div class="flex">
            <div class="ml-auto pr-3 pl-4 text-right text-sm font-normal text-gray-500 sm:pl-0" :class="resolved.totalsPadding">{{ __('Total Net') }}:</div>
            <div class="pr-4 pl-3 text-right text-sm text-gray-500 sm:pr-0" :class="resolved.totalsPadding">{{ money(net) }}</div>
        </div>

        <div v-for="(taxRow, index) in taxRows" :key="index" class="flex">
            <div class="ml-auto pr-3 pl-4 text-right text-sm font-normal text-gray-500 sm:pl-0" :class="resolved.totalsPadding">
                {{ __('Tax') }} {{ percent(taxRow.rate) }}:
            </div>
            <div class="pr-4 pl-3 text-right text-sm text-gray-500 sm:pr-0" :class="resolved.totalsPadding">{{ money(taxRow.total) }}</div>
        </div>

        <div class="flex">
            <div class="ml-auto pr-3 pl-4 text-right text-sm font-semibold text-black sm:pl-0" :class="resolved.totalsPadding">{{ __('Total Gross') }}:</div>
            <div class="pr-4 pl-3 text-right text-sm font-semibold text-black sm:pr-0" :class="resolved.totalsPadding">{{ money(gross) }}</div>
        </div>
    </div>
</template>
