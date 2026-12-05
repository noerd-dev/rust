<script setup lang="ts">
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import ContactLink from '../../../components/detail/fields/ContactLink.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/default/email: the input plus its action link. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, label, required, readonly, placeholder, errors } = useField(props)
</script>

<template>
    <div>
        <InputLabel :for="name" :value="__(label)" :required="required" />

        <div class="flex">
            <input
                v-model="model"
                :readonly="readonly"
                autocomplete="off"
                :placeholder="placeholder ? __(placeholder) : undefined"
                class="focus:ring-brand-border block h-8 w-full appearance-none rounded-lg border border-zinc-200 border-b-zinc-300/80 bg-white py-2 ps-3 pe-3 text-base leading-[1.375rem] text-zinc-700 placeholder-zinc-400 shadow-xs read-only:border-b-zinc-200 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 read-only:shadow-none focus:ring-2 focus:ring-offset-2 focus:outline-none sm:text-sm"
                type="email"
                :id="name"
                :name="name"
            />

            <ContactLink
                kind="email"
                :value="model"
                link-class="mt-0! ml-1! inline-flex h-8 shrink-0 items-center rounded-lg border border-zinc-200 border-b-zinc-300/80 bg-white px-2 text-zinc-500 shadow-xs hover:text-zinc-700"
            />
        </div>
        <InputError :messages="errors" class="mt-2" />
    </div>
</template>
