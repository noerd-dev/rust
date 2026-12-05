<script setup lang="ts">
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import CurrencyInput from '../../../components/detail/fields/CurrencyInput.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/default/input-currency */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { name, label, required, readonly, placeholder, errors } = useField(props)
</script>

<template>
    <div>
        <InputLabel :for="name" :value="__(label)" :required="required" />

        <CurrencyInput
            :name="name"
            :readonly="readonly"
            :placeholder="placeholder"
            input-class="aria-invalid:border-red-500 aria-invalid:ring-red-500 w-full border rounded-lg block read-only:shadow-none appearance-none text-base sm:text-sm py-2 h-8 leading-[1.375rem] bg-white text-zinc-700 read-only:text-zinc-500 placeholder-zinc-400 read-only:placeholder-zinc-400/70 shadow-xs border-zinc-200 border-b-zinc-300/80 read-only:border-b-zinc-200 focus:outline-none focus:ring-2 focus:ring-brand-border focus:ring-offset-2 text-right"
            before-padding="ps-8 pe-3"
            after-padding="ps-3 pe-8"
            symbol-before-class="pointer-events-none absolute inset-y-0 left-0 flex items-center pl-3 text-sm text-zinc-400"
            symbol-after-class="pointer-events-none absolute inset-y-0 right-0 flex items-center pr-3 text-sm text-zinc-400"
        />

        <InputError :messages="errors" class="mt-2" />
    </div>
</template>
