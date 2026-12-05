<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../../runtime/i18n'
import { useDetailForm, useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import type { FieldConfig } from '../../../components/detail/types'

/**
 * themes/default/translatable-text: one value per language, bound to
 * `{name}.{selected language}`. The light blue frame marks the field as
 * language-dependent.
 */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const form = useDetailForm()
const { model, name, label, required, readonly, errors } = useField(props, () => `${props.field.name ?? ''}.${form.value.language ?? ''}`)
// The YAML type `translatableText` is never a valid HTML input type.
const type = computed(() => (['text', 'email', 'url', 'tel'].includes(props.field.type ?? '') ? props.field.type : 'text'))
</script>

<template>
    <div :key="name + form.language">
        <InputLabel :for="name" :value="__(label)" :required="required" />

        <input
            v-model="model"
            :readonly="readonly"
            autocomplete="off"
            class="block h-8 w-full appearance-none rounded-lg border border-sky-300 border-b-sky-400/70 bg-sky-50/30 py-2 ps-3 pe-3 text-base leading-[1.375rem] text-zinc-700 placeholder-zinc-400 shadow-xs read-only:border-b-sky-300/60 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 read-only:shadow-none focus:ring-2 focus:ring-sky-300 focus:ring-offset-2 focus:outline-none sm:text-sm"
            :type="type"
            :id="name"
            :name="name"
        />
        <InputError :messages="errors" class="mt-2" />
    </div>
</template>
