<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import type { FieldConfig } from '../../../components/detail/types'
import { trimDateValue } from '../../../components/detail/fields/date-input'

/** themes/default/input: the generic text/number/date/time input. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, label, required, readonly, placeholder, errors, screen } = useField(props)
const type = computed(() => props.field.type ?? 'text')

onMounted(() => trimDateValue(screen, name.value, type.value))
</script>

<template>
    <div>
        <InputLabel :for="name" :value="__(label)" :required="required" />

        <input
            v-model="model"
            :readonly="readonly"
            autocomplete="off"
            :placeholder="placeholder ? __(placeholder) : undefined"
            :step="field.resolved?.step ?? undefined"
            class="focus:ring-brand-border block h-8 w-full appearance-none rounded-lg border border-zinc-200 border-b-zinc-300/80 bg-white py-2 ps-3 pe-3 text-base leading-[1.375rem] text-zinc-700 placeholder-zinc-400 shadow-xs read-only:border-b-zinc-200 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 read-only:shadow-none focus:ring-2 focus:ring-offset-2 focus:outline-none sm:text-sm"
            :type="type"
            :id="name"
            :name="name"
        />
        <InputError :messages="errors" class="mt-2" />
    </div>
</template>
