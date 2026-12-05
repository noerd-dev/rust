<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../../runtime/i18n'
import { useDetailForm, useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/compact/translatable-text: bound to `{name}.{selected language}`. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const form = useDetailForm()
const { model, name, label, required, readonly, errors } = useField(props, () => `${props.field.name ?? ''}.${form.value.language ?? ''}`)
// The YAML type `translatableText` is never a valid HTML input type.
const type = computed(() => (['text', 'email', 'url', 'tel'].includes(props.field.type ?? '') ? props.field.type : 'text'))
</script>

<template>
    <div :key="name + form.language" class="flex items-center gap-2">
    <InputLabel :for="name" :value="__(label)" :required="required" :title="__(label)" class="w-36 shrink-0 truncate pb-0!" />

        <div class="min-w-0 flex-1">
            <input
                v-model="model"
                :readonly="readonly"
                autocomplete="off"
                class="focus:ring-sky-300 block h-7 w-full appearance-none rounded-sm border border-sky-300 bg-sky-50/30 py-1 ps-2 pe-2 text-base text-zinc-700 placeholder-zinc-400 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 focus:ring-1 focus:outline-none sm:text-sm"
                :type="type"
                :id="name"
                :name="name"
            />
            <InputError :messages="errors" class="mt-2" />
        </div>
    </div>
</template>
