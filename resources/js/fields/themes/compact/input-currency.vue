<script setup lang="ts">
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import CurrencyInput from '../../../components/detail/fields/CurrencyInput.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/compact/input-currency */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { name, label, required, readonly, placeholder, errors } = useField(props)
</script>

<template>
    <div class="flex items-center gap-2">
    <InputLabel :for="name" :value="__(label)" :required="required" :title="__(label)" class="w-36 shrink-0 truncate pb-0!" />

        <div class="min-w-0 flex-1">
            <CurrencyInput
                :name="name"
                :readonly="readonly"
                :placeholder="placeholder"
                input-class="aria-invalid:border-red-500 aria-invalid:ring-red-500 w-full border border-zinc-200 rounded-sm block read-only:shadow-none appearance-none text-base sm:text-sm py-1 h-7 bg-white text-zinc-700 read-only:text-zinc-500 placeholder-zinc-400 read-only:placeholder-zinc-400/70 focus:outline-none focus:ring-1 focus:ring-brand-border text-right"
                before-padding="ps-7 pe-2"
                after-padding="ps-2 pe-7"
                symbol-before-class="pointer-events-none absolute inset-y-0 left-0 flex items-center pl-2 text-sm text-zinc-400"
                symbol-after-class="pointer-events-none absolute inset-y-0 right-0 flex items-center pr-2 text-sm text-zinc-400"
            />
            <InputError :messages="errors" class="mt-2" />
        </div>
    </div>
</template>
