<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import { trimDateValue } from '../../../components/detail/fields/date-input'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/compact/input: label left, control right. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, label, required, readonly, placeholder, errors, screen } = useField(props)
const type = computed(() => props.field.type ?? 'text')

onMounted(() => trimDateValue(screen, name.value, type.value))
</script>

<template>
    <div class="flex items-center gap-2">
    <InputLabel :for="name" :value="__(label)" :required="required" :title="__(label)" class="w-36 shrink-0 truncate pb-0!" />

        <div class="min-w-0 flex-1">
            <input
                v-model="model"
                :readonly="readonly"
                autocomplete="off"
                :placeholder="placeholder ? __(placeholder) : undefined"
                :step="field.resolved?.step ?? undefined"
                class="focus:ring-brand-border block h-7 w-full appearance-none rounded-sm border border-zinc-200 bg-white py-1 ps-2 pe-2 text-base text-zinc-700 placeholder-zinc-400 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 focus:ring-1 focus:outline-none sm:text-sm"
                :type="type"
                :id="name"
                :name="name"
            />
            <InputError :messages="errors" class="mt-2" />
        </div>
    </div>
</template>
