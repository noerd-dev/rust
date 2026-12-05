<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useField } from '../../../composables/useDetailForm'
import NumberedRow from '../../../components/detail/NumberedRow.vue'
import { trimDateValue } from '../../../components/detail/fields/date-input'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/numbered/input: the gray numbered row around the input. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, readonly, screen } = useField(props)
const type = computed(() => props.field.type ?? 'text')

onMounted(() => trimDateValue(screen, name.value, type.value))
</script>

<template>
    <NumberedRow :field="field">
        <input
            v-model="model"
            :readonly="readonly"
            autocomplete="off"
            class="block h-9 w-full appearance-none rounded-none border border-zinc-400 bg-white py-1.5 ps-2 pe-2 text-base text-zinc-700 placeholder-zinc-400 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 focus:border-dotted focus:border-zinc-600 focus:ring-0 focus:outline-none sm:text-sm"
            :step="field.resolved?.step ?? undefined"
            :type="type"
            :id="name"
            :name="name"
        />
    </NumberedRow>
</template>
