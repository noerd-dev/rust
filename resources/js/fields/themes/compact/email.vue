<script setup lang="ts">
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import ContactLink from '../../../components/detail/fields/ContactLink.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/compact/email: the input plus its action link. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, label, required, readonly, placeholder, errors } = useField(props)
</script>

<template>
    <div class="flex items-center gap-2">
    <InputLabel :for="name" :value="__(label)" :required="required" :title="__(label)" class="w-36 shrink-0 truncate pb-0!" />

        <div class="min-w-0 flex-1">
            <div class="flex">
                <input
                    v-model="model"
                    :readonly="readonly"
                    autocomplete="off"
                    :placeholder="placeholder ? __(placeholder) : undefined"
                    class="focus:ring-brand-border block h-7 w-full appearance-none rounded-sm border border-zinc-200 bg-white py-1 ps-2 pe-2 text-base text-zinc-700 placeholder-zinc-400 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 focus:ring-1 focus:outline-none sm:text-sm"
                    type="email"
                    :id="name"
                    :name="name"
                />

                <ContactLink kind="email" :value="model" link-class="mt-0! ml-1! inline-flex h-7 shrink-0 items-center rounded-sm border border-zinc-200 bg-white px-1.5 text-zinc-500 hover:text-zinc-700" />
            </div>
            <InputError :messages="errors" class="mt-2" />
        </div>
    </div>
</template>
