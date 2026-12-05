<script setup lang="ts">
import { computed } from 'vue'
import { useOptionalScreen } from '../../composables/useScreen'
import { __ } from '../../runtime/i18n'
import InputLabel from '../ui/InputLabel.vue'
import InputError from '../ui/InputError.vue'

/**
 * The row chrome of the numbered theme — gray
 * full-width row with a leading number, a right-aligned label and the control
 * in a fixed-width slot on the right.
 */
const props = withDefaults(
    defineProps<{
        field?: Record<string, any> | null
        labelTop?: boolean
        /** false when the slotted element renders its own validation message */
        showError?: boolean
        /** Messages to show instead of the screen's errors of the field name. */
        messages?: string[] | null
    }>(),
    { field: null, labelTop: false, showError: true, messages: null },
)

const screen = useOptionalScreen()
const name = computed(() => props.field?.name ?? '')
const errors = computed(() => props.messages ?? screen?.errors.value[name.value] ?? [])
</script>

<template>
    <div class="flex w-full gap-3 rounded-sm bg-zinc-100 px-2 py-1.5" :class="labelTop ? 'items-start' : 'items-center'">
        <div class="w-8 shrink-0 text-right text-sm text-zinc-400 tabular-nums" :class="labelTop ? 'pt-1' : ''">
            {{ field?.number }}
        </div>

        <InputLabel
            :for="name"
            :value="__(field?.label ?? '')"
            :required="!!field?.required"
            :help-text="field?.helpText ?? null"
            :title="__(field?.label ?? '')"
            class="min-w-0 flex-1 truncate pb-0! text-right font-normal!"
            :class="labelTop ? 'pt-1' : ''"
        />

        <div class="w-1/2 shrink-0">
            <slot />
            <InputError v-if="showError" :messages="errors" class="mt-2" />
        </div>
    </div>
</template>
